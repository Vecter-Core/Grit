# graphq

Chạy `graphq g dist`. Tệp ASCII chứa n (1..32), tiếp theo là các bộ u v w phân cách bởi khoảng trắng, tab, CR hoặc LF. Cung u→v, đỉnh từ 0 đến n−1, trọng số nguyên 0..10⁹. Cho phép cung song song và khuyên. Sai dữ liệu trả 2.

- dist in từng khoảng cách từ 0 theo số đỉnh, mỗi dòng một giá trị, dấu - nếu không tới được.
- path u v in các đỉnh từ u tới v trên một đường ngắn nhất, mỗi dòng một đỉnh, hoặc - nếu không tới được. Khi hòa, Dijkstra lấy đỉnh nhỏ nhất và giữ tiền nhiệm đầu tiên.
- mst in tổng trọng số cây khung nhỏ nhất khi bỏ hướng hoặc - nếu rời rạc.
- scc in cho mỗi đỉnh số nhỏ nhất trong thành phần liên thông mạnh của nó.
- topo in từng đỉnh nguồn nhỏ nhất còn lại rồi cycle nếu bị kẹt.

Edition 2. Dijkstra dùng hàng đợi quét, Prim dùng hàng đợi sắp giảm. Hai truy vấn còn lại dùng bao đóng bắc cầu.
