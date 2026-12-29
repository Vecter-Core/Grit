#![forbid(unsafe_code)]
//! gt-stack (M2): MỘT chỗ chung để chạy mã đệ quy trên AST trong luồng có stack lớn (ADR-015).
//!
//! `gt_ast::MAX_DEPTH` chỉ bảo đảm cây không sâu hơn giới hạn; nó KHÔNG bảo đảm stack của luồng gọi đủ
//! (ở bản debug mỗi mức lồng đi qua nhiều khung đệ quy). Vì vậy mọi pass đệ quy (parser, types, borrowck, …)
//! phải chạy qua [`run_with_big_stack`]. Stack cố định (không đo theo địa chỉ) để kết quả không phụ thuộc chế độ build (D9).
use std::fmt;

/// Stack của luồng chạy pass: 64 MiB (địa chỉ ảo, cấp dần theo nhu cầu).
pub const BIG_STACK_BYTES: usize = 64 * 1024 * 1024;

/// Lỗi khi chạy pass. Cả hai đều là lỗi nội bộ của compiler (ICE `E9901`), không phải lỗi của người dùng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StackError {
    /// Không tạo được luồng (hết bộ nhớ?).
    Spawn(String),
    /// Mã trong luồng bị panic; chứa thông điệp panic.
    Panic(String),
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StackError::Spawn(m) => write!(f, "không tạo được luồng stack lớn: {m}"),
            StackError::Panic(m) => write!(f, "panic nội bộ: {m}"),
        }
    }
}

impl std::error::Error for StackError {}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic không có thông điệp".to_string()
    }
}

/// Chạy `f` trong một luồng riêng có [`BIG_STACK_BYTES`] stack; `f` được phép mượn dữ liệu của người gọi.
/// Panic bị bắt và trả về `StackError::Panic` (không bao giờ làm sập tiến trình).
pub fn run_with_big_stack<T, F>(f: F) -> Result<T, StackError>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("gt-big-stack".to_string())
            .stack_size(BIG_STACK_BYTES)
            .spawn_scoped(scope, f)
            .map_err(|e| StackError::Spawn(e.to_string()))?;
        handle
            .join()
            .map_err(|p| StackError::Panic(panic_message(p.as_ref())))
    })
}
/// `false` khi tiến trình bị giới hạn không gian địa chỉ (`ulimit -v`) hoặc vùng dữ liệu (`ulimit -d`; chỉ đọc được trên Linux). Mỗi luồng
/// thêm stack và vùng cấp phát riêng, tính vào cả hai, nên ở giới hạn đó bản song song hết bộ nhớ ở nơi bản tuần tự vẫn chạy được: nơi gọi
/// [`map_parallel`] hỏi hàm này trước và đi đường tuần tự.
#[must_use]
pub fn parallel_allowed() -> bool {
    !std::fs::read_to_string("/proc/self/limits").is_ok_and(|s| limits_cap_memory(&s))
}

fn limits_cap_memory(limits: &str) -> bool {
    ["Max address space", "Max data size"].iter().any(|name| {
        limits
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .is_some_and(|soft| soft != "unlimited")
    })
}

/// Số luồng tối đa của [`map_parallel`].
pub const MAX_WORKERS: usize = 8;

/// Chạy `job(i, state)` cho mọi `i` trong `0..n` trên tối đa [`MAX_WORKERS`] luồng stack lớn (không quá số lõi); mỗi luồng tự tạo `state`
/// bằng `init`. Kết quả trả theo thứ tự `i`, nên không phụ thuộc lịch chạy. Panic trong một luồng được ném lại ở luồng gọi (pass thành ICE
/// như khi chạy tuần tự). Tạo được ít luồng hơn thì các luồng có được làm hết việc; không tạo được luồng nào thì luồng gọi tự làm.
pub fn map_parallel<S, T: Send>(
    n: usize,
    init: impl Fn() -> S + Sync,
    job: impl Fn(usize, &mut S) -> T + Sync,
) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut state = init();
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= n {
                break done;
            }
            // panic được giữ lại theo chỉ số; luồng này dừng vì `state` có thể đã hỏng
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(i, &mut state)));
            let failed = r.is_err();
            done.push((i, r));
            if failed {
                break done;
            }
        }
    };
    let workers = std::thread::available_parallelism().map_or(1, |c| c.get().min(MAX_WORKERS));
    let mut out = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(n))
            .filter_map(|_| {
                std::thread::Builder::new()
                    .name("gt-worker".to_string())
                    .stack_size(BIG_STACK_BYTES)
                    .spawn_scoped(scope, work)
                    .ok()
            })
            .collect();
        let mut out = Vec::with_capacity(n);
        for h in handles {
            match h.join() {
                Ok(done) => out.extend(done),
                Err(payload) => std::panic::resume_unwind(payload),
            }
        }
        out
    });
    // còn việc chưa ai nhận (không tạo được luồng, hoặc mọi luồng đã dừng vì panic): làm nốt ở đây. Sau một panic thì không cần: chỉ số được nhận
    // theo thứ tự tăng nên mọi việc đứng trước việc panic đều đã chạy
    if out.len() < n && out.iter().all(|(_, r)| r.is_ok()) {
        out.extend(work());
    }
    out.sort_by_key(|(i, _)| *i);
    // ném lại panic của việc có chỉ số nhỏ nhất: đúng cái bản tuần tự gặp đầu tiên
    out.into_iter()
        .map(|(_, r)| r.unwrap_or_else(|payload| std::panic::resume_unwind(payload)))
        .collect()
}

#[cfg(test)]
mod map_parallel_tests {
    use super::{limits_cap_memory, map_parallel};

    #[test]
    fn a_memory_limit_is_read_from_the_soft_column() {
        let line = |soft: &str| {
            format!("Limit  Soft  Hard  Units\nMax address space  {soft}  unlimited  bytes\n")
        };
        assert!(limits_cap_memory(&line("1200000000")));
        assert!(!limits_cap_memory(&line("unlimited")));
        assert!(!limits_cap_memory(""));
        // `ulimit -d` cũng tính stack và vùng cấp phát của luồng con
        let data = "Max data size  389120000  unlimited  bytes\nMax address space  unlimited  unlimited  bytes\n";
        assert!(limits_cap_memory(data));
        assert!(!limits_cap_memory(
            "Max data size  unlimited  unlimited  bytes\nMax address space  unlimited  unlimited  bytes\n"
        ));
    }

    /// Nhiều việc cùng panic: lời báo phải là của việc có chỉ số NHỎ NHẤT, như khi chạy tuần tự, không tuỳ luồng nào về trước.
    #[test]
    fn map_parallel_rethrows_the_panic_of_the_lowest_index() {
        for _ in 0..20 {
            let caught = std::panic::catch_unwind(|| {
                map_parallel(
                    16,
                    || (),
                    |i, ()| {
                        if i == 2 {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        assert!(i < 2, "boom {i}");
                        i
                    },
                )
            });
            let msg = caught.expect_err("panic phải tới người gọi");
            assert_eq!(
                msg.downcast_ref::<String>().map(String::as_str),
                Some("boom 2")
            );
        }
    }

    #[test]
    fn map_parallel_keeps_index_order_and_rethrows_a_worker_panic() {
        let out = map_parallel(
            500,
            || 0u32,
            |i, seen| {
                *seen += 1;
                i * 2
            },
        );
        assert_eq!(out, (0..500).map(|i| i * 2).collect::<Vec<_>>());
        assert!(map_parallel(0, || (), |i, ()| i).is_empty());
        let caught = std::panic::catch_unwind(|| {
            map_parallel(
                100,
                || (),
                |i, ()| {
                    assert!(i != 41, "boom {i}");
                    i
                },
            )
        });
        let msg = caught.expect_err("panic must reach the caller");
        assert_eq!(
            msg.downcast_ref::<String>().map(String::as_str),
            Some("boom 41")
        );
    }
}
