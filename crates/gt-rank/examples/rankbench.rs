//! R8: so M8 với "đoán-rồi-kiểm" (gt-rank đoán, gt-invcheck + kernel kiểm) trên chương trình của `term_oracle`, kèm ORACLE: không chương
//! trình nào được R8 nhận mà cạn nhiên liệu trên đầu vào trải cả số âm và gần cận kiểu.
//! Dùng: `rankbench N [strip] [narrow] [show=K]`. `narrow`: đổi kiểu của chương trình thành `u8`/`i8` (hằng của bộ sinh < 20) để chạy
//! tới biên kiểu nằm gọn trong nhiên liệu ⇒ "cạn nhiên liệu" gần như chắc chắn là lặp vô hạn thật (oracle có nghĩa với cả vòng dừng do abort).
#[path = "../tests/support/bench.rs"]
mod bench;
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-term/tests/support/loopgen.rs"]
mod loopgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

fn main() {
    let n: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1500);
    let strip = std::env::args().any(|a| a == "strip");
    let narrow = std::env::args().any(|a| a == "narrow");
    let show: usize = std::env::args()
        .find_map(|a| a.strip_prefix("show=").and_then(|v| v.parse().ok()))
        .unwrap_or(0);
    let t0 = std::time::Instant::now();
    for (k, v) in &bench::survey(n, strip, narrow, show) {
        println!("{v:6}  {k}");
    }
    println!("thời gian {:.1}s", t0.elapsed().as_secs_f64());
}
