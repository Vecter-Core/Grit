//! FB-P2-07 (2026-11-30): chu trình khởi tạo/đọc qua `□`/`■`, hàm VÀ thân hợp đồng `⊳`/`⊲`. Bộ sinh: 3 hằng/tĩnh + 3 hàm, mỗi thân (khởi tạo,
//! thân hàm, `⊳`, `⊲`) đọc/gọi ngẫu nhiên các mục khác. Mô hình ĐỘC LẬP (Rust): có chu trình trong đồ thị "thân → mục nó đọc/gọi" (thân
//! hợp đồng tính là của hàm sở hữu, vì kiểm lúc chạy chạy nó mỗi lần gọi) ⇔ `gritc check` ĐỎ chỉ E0703; không chu trình ⇔ xanh.
//! V4-03: thêm nút `D` = `drop` người dùng của `Bomb`; thân (hằng/tĩnh/hàm) tạo một `Bomb` cục bộ (hết phạm vi ⇒ `Drop` ngầm gọi `D`) có cạnh `thân → D`;
//! `D` đọc/gọi ngẫu nhiên các mục khác (trước sửa: `const_cycles` bỏ `TerminatorKind::Drop` nên chu trình qua `D` lọt, exe SIGSEGV).
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const ITEMS: usize = 3;

/// có chu trình (kể cả tự vòng) trong đồ thị `adj`
fn has_cycle(adj: &[Vec<usize>]) -> bool {
    // 0 = chưa thăm, 1 = trên ngăn xếp, 2 = xong
    fn dfs(v: usize, adj: &[Vec<usize>], st: &mut [u8]) -> bool {
        st[v] = 1;
        for &w in &adj[v] {
            if st[w] == 1 || (st[w] == 0 && dfs(w, adj, st)) {
                return true;
            }
        }
        st[v] = 2;
        false
    }
    let mut st = vec![0u8; adj.len()];
    (0..adj.len()).any(|v| st[v] == 0 && dfs(v, adj, &mut st))
}

#[test]
fn initialiser_cycles_through_functions_and_contracts_match_an_independent_model() {
    let mut r = Rng(0xC0_57C1_C1E5);
    let (mut red, mut green, mut via_contract, mut via_drop) = (0usize, 0usize, 0usize, 0usize);
    let dir = std::env::temp_dir().join(format!("gt-const-cycle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    for case in 0..300 {
        // nút 0..ITEMS = hằng/tĩnh `Ki`, ITEMS..2·ITEMS = hàm `fj`
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); 2 * ITEMS + 1];
        let drop_node = 2 * ITEMS;
        // thân nào tạo `Bomb` cục bộ (cạnh ngầm `thân → D` qua `Drop`)
        let mut makes_bomb: Vec<usize> = Vec::new();
        let mut contract_edge = false;
        // một biểu thức đọc/gọi ngẫu nhiên; `from` là nút sở hữu (không cho hằng đọc chính nó TRỰC TIẾP — lỗi khác, ngoài phạm vi)
        let expr = |from: usize, arg: &str, adj: &mut Vec<Vec<usize>>, r: &mut Rng| -> String {
            let mut e = String::from("0u64");
            for to in 0..2 * ITEMS {
                if (from < ITEMS && to == from) || r.below(10) != 0 {
                    continue;
                }
                adj[from].push(to);
                if to < ITEMS {
                    e.push_str(&format!(" +% K{to}"));
                } else {
                    e.push_str(&format!(" +% f{}({arg})", to - ITEMS));
                }
            }
            e
        };
        let mut src = String::from("▢ Bomb { x: u64 }\n");
        // `D`: thân `drop` đọc/gọi ngẫu nhiên các mục (không tạo `Bomb`: tự đệ quy qua chính nó là ca riêng của `E0703_const_cycle_through_drop`)
        let dbody = expr(drop_node, "1u64", &mut adj, &mut r);
        src.push_str(&format!(
            "⊐ Drop for Bomb {{ ƒ drop(&!self) ! ∅ {{ _u ≔ {dbody}; }} }}\n"
        ));
        for i in 0..ITEMS {
            let kw = if r.below(2) == 0 { "□" } else { "■" };
            let mut e = expr(i, "1u64", &mut adj, &mut r);
            if r.below(4) == 0 {
                makes_bomb.push(i);
                e = format!("{{ _b ≔ Bomb {{ x: 0u64 }}; {e} }}");
            }
            src.push_str(&format!("{kw} K{i}: u64 ≔ {e};\n"));
        }
        for j in 0..ITEMS {
            let n = ITEMS + j;
            let mut body = expr(n, "x", &mut adj, &mut r);
            if r.below(4) == 0 {
                makes_bomb.push(n);
                body = format!("_b ≔ Bomb {{ x: 0u64 }}; {body}");
            }
            let mut contracts = String::new();
            if r.below(2) == 0 {
                let before = adj[n].len();
                let p = expr(n, "x", &mut adj, &mut r);
                contract_edge |= adj[n].len() > before;
                contracts.push_str(&format!(" ⊳ {p} >= 0u64"));
            }
            if r.below(2) == 0 {
                let before = adj[n].len();
                let q = expr(n, "x", &mut adj, &mut r);
                contract_edge |= adj[n].len() > before;
                contracts.push_str(&format!(" ⊲ ({q}) +% result >= 0u64"));
            }
            src.push_str(&format!(
                "ƒ f{j}(x: u64) → u64 ! ∅{contracts} {{ {body} }}\n"
            ));
        }
        src.push_str("ƒ main() → u64 ! ∅ { K0 }\n");
        let plain_cycle = has_cycle(&adj);
        for n in &makes_bomb {
            adj[*n].push(drop_node);
        }
        let want_red = has_cycle(&adj);
        let f = dir.join(format!("c{case}.gt"));
        std::fs::write(&f, &src).expect("ghi");
        let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .args(["check", "--json"])
            .arg(&f)
            .output()
            .expect("chạy gritc");
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        let line = text
            .lines()
            .rev()
            .find(|l| l.starts_with('{'))
            .unwrap_or("");
        let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
        let verdict = v["verdict"].as_str().unwrap_or("");
        let codes: Vec<&str> = v["diagnostics"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|d| d["level"].as_str() == Some("error"))
                    .filter_map(|d| d["code"].as_str())
                    .collect()
            })
            .unwrap_or_default();
        if want_red {
            assert_eq!(verdict, "red", "ca {case}: {codes:?}\n{src}");
            assert!(
                !codes.is_empty() && codes.iter().all(|c| *c == "E0703"),
                "ca {case}: {codes:?}\n{src}"
            );
            red += 1;
            via_contract += usize::from(contract_edge);
            via_drop += usize::from(!plain_cycle);
        } else {
            assert_eq!(verdict, "green", "ca {case}: {codes:?}\n{src}");
            green += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    // phủ cả hai phía và có ca đỏ mà hợp đồng góp cạnh
    assert!(
        red >= 20 && green >= 20 && via_contract >= 10 && via_drop >= 10,
        "red {red} green {green} qua hợp đồng {via_contract} qua Drop {via_drop}"
    );
}
