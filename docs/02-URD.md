# WISCHECK — TÀI LIỆU YÊU CẦU NGƯỜI DÙNG (URD)

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản | 1.2 (đồ án hết môn) |
| Ngày | 25/12/2026, đối chiếu với bản `v0.6.0` |
| Tài liệu liên quan | [01-ke-hoach-phat-trien.md](01-ke-hoach-phat-trien.md) · [03-SRS.md](03-SRS.md) · [04-API.md](04-API.md) |
| Quy ước | Tiêu chí nghiệm thu viết theo dạng **"Khi … thì …"**. Mã BR-xx tham chiếu [SRS §5](03-SRS.md#5-quy-tắc-nghiệp-vụ-business-rules) |

---

## 1. Giới thiệu

### 1.1 Mục đích
URD mô tả **người dùng cần gì và vì sao**, dưới góc nhìn nghiệp vụ. Tài liệu là đầu vào cho SRS (đặc tả kỹ thuật), thiết kế UX và bộ testcase.

### 1.2 Phạm vi
Tài liệu thuộc **đồ án hết môn** Wischeck: một web app (trang người dùng + trang quản trị), gửi thông báo qua Telegram và Email. Gồm 19 tính năng (F01–F21; F17, F19 đã loại vì không phù hợp với web). Hành lang đang chạy: Nhật Bản, Hàn Quốc, Trung Quốc → Việt Nam (JPY, KRW, CNY → VND).

Mỗi tính năng/use case được gắn **mức ưu tiên** (xem [Kế hoạch §4.2](01-ke-hoach-phat-trien.md#42-danh-mục-tính-năng-theo-mức-ưu-tiên)):
- **P1 — Lõi** (tuần 1–8) và **P2 — Mở rộng** (tuần 9–12): bắt buộc làm.
- **P3 — Tùy chọn** (tuần 13–14): làm nếu còn thời gian.
- **HPT — Hướng phát triển:** không làm trong đồ án; đặc tả được giữ lại để trình bày ở chương hướng phát triển.

### 1.3 Thuật ngữ

| Thuật ngữ | Giải thích |
|---|---|
| Thực nhận | Số VND người nhận ở Việt Nam thực sự nhận được, sau khi đã trừ mọi loại phí |
| Tỷ giá thị trường (mid-market) | Trung bình giá mua và giá bán trên thị trường liên ngân hàng; dùng làm mốc chuẩn |
| Phí ẩn / FX markup | Phần chênh lệch giữa tỷ giá nhà cung cấp áp dụng và tỷ giá thị trường, quy ra VND |
| Nhà cung cấp (Provider) | Công ty/ngân hàng cung cấp dịch vụ chuyển tiền quốc tế |
| Sản phẩm (Product) | Một tổ hợp cụ thể của nhà cung cấp: hành lang + phương thức nộp + phương thức nhận |
| Hành lang (Corridor) | Cặp nước/tiền tệ gửi → nhận, ví dụ JPY→VND |
| Mốc ngân hàng | Số VND nếu đổi theo tỷ giá mua chuyển khoản của Vietcombank; chỉ để đối chiếu, không phải một kênh trong bảng xếp hạng |
| Click-out | Người dùng bấm từ Wischeck sang trang/app của nhà cung cấp |
| ETA | Thời điểm tiền dự kiến về tài khoản người nhận |

---

## 2. Người dùng & persona

### 2.1 Tác nhân (Actors)

| Mã | Tác nhân | Mô tả |
|---|---|---|
| A1 | Khách (Guest) | Người lao động chưa đăng nhập. Dùng được các tính năng so sánh, biểu đồ, hướng dẫn, kiểm tra lừa đảo |
| A2 | Thành viên (Member) | Đã đăng nhập. Dùng thêm cảnh báo, nhắc nhở, đánh giá, nhật ký gửi tiền, hỏi đáp |
| A3 | Người nhận (Recipient) | Người nhà ở VN, mở link theo dõi hoặc xem phiếu so sánh; không cần tài khoản |
| A4 | Vận hành dữ liệu (Data Ops) | Quản lý nhà cung cấp, biểu phí, tỷ giá, giấy phép, ưu đãi |
| A5 | Kiểm duyệt viên (Moderator) | Duyệt đánh giá, hỏi đáp, báo cáo lừa đảo |
| A6 | Quản trị (Admin) | Phân quyền, cấu hình hệ thống, xem báo cáo |
| A7 | Đối tác (Partner) | Đại diện nhà cung cấp; đăng nhập web app (cổng đối tác) để phản hồi đánh giá, đề xuất cập nhật biểu phí, xem thống kê tổng hợp |
| S1 | Hệ thống | Các job tự động: thu thập dữ liệu, gửi cảnh báo, nhắc nhở |

### 2.2 Persona

**P-01 — Anh Tuấn, 27 tuổi, thực tập sinh kỹ năng tại Aichi (Nhật)**
- Lương khoảng 180.000 JPY/tháng, gửi về nhà 80.000–120.000 JPY vào khoảng ngày 25–28 hằng tháng.
- Dùng điện thoại Android tầm trung; ngày nào cũng dùng Zalo, Facebook, LINE (công ty dùng LINE).
- Hay nộp tiền mặt ở cửa hàng tiện lợi vì ngại thao tác ngân hàng tiếng Nhật.
- *Nỗi đau:* "App ghi miễn phí mà sao tiền về ít hơn bạn cùng phòng gửi app khác?"

**P-02 — Chị Lan, 32 tuổi, lao động EPS tại Gyeonggi (Hàn)**
- Gửi tiền hằng tháng, đang dành dụm để xây nhà, có lúc cần gửi khoản lớn 10–20 triệu KRW.
- *Nỗi đau:* bị app yêu cầu chứng minh nguồn tiền, tiền bị treo 1 tuần.

**P-03 — Minh, 24 tuổi, lao động nhà máy tại Đài Trung (Đài Loan)**
- Mới sang được 2 tháng, chưa có thẻ ARC chính thức, bị người quen giới thiệu "chuyển tay" tỷ giá cao. Tuyến Đài Loan thuộc HPT; hiện Minh dùng được trang kiểm tra kênh và hướng dẫn.
- *Nỗi đau:* không biết kênh nào hợp pháp, sợ bị lừa.

**P-04 — Cô Hoa, 55 tuổi, mẹ của Tuấn, ở Nghệ An (người nhận)**
- Dùng Zalo, nhận tiền qua tài khoản ngân hàng hoặc ra quầy nhận tiền mặt.
- *Nỗi đau:* cuối tuần không thấy tiền về, gọi hỏi con nhiều lần.

**P-05 — Quản trị dữ liệu (một thành viên nhóm đóng vai)**
- Theo dõi dữ liệu thu thập tự động, duyệt tỷ giá bị giữ lại, cập nhật giấy phép và ưu đãi; xử lý báo sai giá.

---

## 3. Danh sách use case

| Mã UC | Tên use case | Tác nhân | Tính năng | Giai đoạn |
|---|---|---|---|---|
| UC-01 | So sánh chi phí theo số tiền thực nhận | A1, A2 | F01 | P1 |
| UC-02 | Xem chi tiết bóc tách phí của một kênh | A1, A2 | F01 | P1 |
| UC-03 | Lọc theo phương thức nộp, nhận và tốc độ | A1, A2 | F02 | P1 |
| UC-04 | Xem biểu đồ biến động tỷ giá | A1, A2 | F03 | P1 |
| UC-05 | Xem hồ sơ nhà cung cấp & giấy phép | A1, A2 | F10 | P1 |
| UC-06 | Chuyển sang nhà cung cấp (click-out) | A1, A2 | F01 | P1 |
| UC-07 | Báo sai giá | A1, A2 | F01 | P1 |
| UC-08 | Quản lý nhà cung cấp, sản phẩm, biểu phí, giấy phép | A4 | ADM | P1 |
| UC-09 | Xem nhãn "Gửi ngay hay chờ thêm" | A1, A2 | F04 | P2 |
| UC-10 | Đăng ký/đăng nhập | A1 | AUTH | P2 |
| UC-11 | Liên kết kênh nhận thông báo (Telegram, Email; Zalo/LINE/Messenger là HPT) | A2 | NTF | P2 |
| UC-12 | Tạo/sửa/xóa cảnh báo tỷ giá | A2 | F05 | P2 |
| UC-13 | Xem và dùng ưu đãi | A1, A2 | F06 | P3 |
| UC-14 | Đặt nhắc gửi định kỳ & xem gợi ý ngày gửi | A2 | F07 | P3 |
| UC-15 | So sánh gộp đơn và gửi lẻ | A1, A2 | F11 | P2 |
| UC-16 | Tạo phiếu so sánh gửi người nhà | A1, A2 | F13 | P2 |
| UC-17 | Quy đổi lương & tăng ca | A1, A2 | F20 | P2 |
| UC-18 | Viết đánh giá có xác minh | A2 | F08 | HPT |
| UC-19 | Kiểm duyệt đánh giá/nội dung | A5 | F08, F21 | HPT |
| UC-20 | Xem hướng dẫn eKYC | A1, A2 | F09 | P3 |
| UC-21 | Kiểm tra hồ sơ gửi tiền | A1, A2 | F16 | HPT |
| UC-22 | Kiểm tra lừa đảo & giấy phép | A1, A2 | F18 | P3 |
| UC-23 | Hỏi đáp cộng đồng | A1 (xem), A2 (đăng) | F21 | HPT |
| UC-24 | Tối ưu chia luồng khoản tiền lớn | A1, A2 | F12 | P2 |
| UC-25 | Tạo link theo dõi cho người nhận | A2 | F14 | P3 |
| UC-26 | Xem trạng thái dự kiến (người nhận) | A3 | F14 | P3 |
| UC-27 | Ghi nhật ký gửi tiền & xuất hồ sơ thuế | A2 | F15 | HPT |
| ~~UC-28~~ | ~~Sổ thu chi 2 đồng tiền~~ — đã loại (không phù hợp web) | — | F17 | — |
| ~~UC-29~~ | ~~Tìm điểm nạp/rút tiền mặt gần đây~~ — đã loại (không phù hợp web) | — | F19 | — |
| UC-30 | Đối tác dùng cổng đối tác trên web | A7 | DATA, F08 | HPT |

### 3.1 Tình trạng và tiêu chí chưa đạt

Đối chiếu với bản `v0.6.0` (23/12/2026). Các tiêu chí nghiệm thu ở §4 và §5 giữ nguyên làm mục tiêu; bảng dưới ghi những điểm bản hiện tại **chưa đạt** hoặc làm khác.

| Use case | Tình trạng | Chưa đạt hoặc làm khác |
|---|---|---|
| UC-01 | Đang chạy | Vượt hạn mức chỉ ghi "Vượt hạn mức tối đa mỗi lần", chưa ghi con số và chưa gợi ý chia luồng. Không có vị trí tài trợ nên AC-01.4 không phát sinh |
| UC-02 | Một phần | Chi tiết phí nằm ngay trên thẻ (tổng chi phí, phí, tỷ giá, thanh tỷ lệ), không có nút "Chi tiết" riêng. Hạn mức xem ở trang hồ sơ; chưa hiện giờ chốt |
| UC-03 | Đang chạy | AC-03.4: chưa nhớ bộ lọc cho lần sau; tham số vẫn nằm trong URL. AC-03.3: chưa có lịch lễ Hàn Quốc, Trung Quốc và Tết Nguyên đán |
| UC-04 | Một phần | Mặc định 30 ngày, một điểm mỗi ngày. Chưa chạm để xem từng ngày, chưa có lớp "kênh tốt nhất". AC-04.2: ngày thiếu dữ liệu bị nối thẳng, chưa đứt đoạn |
| UC-05 | Đang chạy | AC-05.2: cảnh báo và nhắc nhở chưa có ghi chú khi giấy phép bị thu hồi. Chưa liệt kê giấy tờ eKYC và ưu đãi trên hồ sơ |
| UC-06 | Đang chạy | Chưa có nhắc nhanh trước khi chuyển trang; lời nhắc nằm ở cuối danh sách kết quả |
| UC-07 | Đang chạy | Chưa đính kèm ảnh. Đủ 3 báo cáo thì gắn nhãn "Đang kiểm tra lại"; chưa có mức ưu tiên cho báo cáo |
| UC-08 | Đang chạy | AC-08.1: biểu phí mới có hiệu lực ngay khi lưu, chưa chọn được ngày; nhật ký lưu người sửa và giá trị sau, chưa lưu giá trị trước |
| UC-09, 15, 24 | Đang chạy | — |
| UC-10 | Đã viết, đã tắt trên web từ `v0.6.0` | Người dùng thường không có tài khoản; chỉ quản trị viên đăng nhập qua `/admin`. AC-10.1 chưa có. AC-10.2: xóa ngay, không gửi thư xác nhận |
| UC-11, 12 | Đã viết, đã tắt trên web từ `v0.6.0` | Cần tài khoản (UC-10). AC-11.2: chưa tự phát hiện bot bị chặn, chưa có kênh dự phòng. AC-12.4: "TẮT" tạm dừng mọi cảnh báo, không phải từng cái. Cảnh báo theo thực nhận chưa chọn được kênh cụ thể |
| UC-13 | Đang chạy | — |
| UC-14, 25, 26 | Đã viết, đã tắt trên web từ `v0.6.0` | Cần tài khoản (UC-10) |
| UC-16 | Đang chạy | AC-16.1: dòng miễn trừ trên ảnh nhỏ hơn mức 28px (26px); thời gian tạo ảnh chưa được đo chính thức |
| UC-17 | Đang chạy | Hệ số mặc định theo thông lệ ở Nhật cho mọi tuyến (sửa được), chưa có nguồn tham chiếu |
| UC-20 | Mức cơ bản | Có 2 bài, chưa có ảnh minh họa đúng/sai |
| UC-22 | Mức cơ bản | Chỉ đối chiếu danh sách cấp phép (mức 🟢 và 🟡). Chưa có cảnh báo 🔴 và chưa nhận báo cáo kênh đáng ngờ |
| UC-18, 19, 21, 23, 27, 30 | Không làm | HPT |

Yêu cầu chung §6: UX-05 mới hiện giờ Việt Nam; UX-06 và bộ câu hỏi SUS chưa được kiểm thử với người dùng.

---

## 4. Đặc tả use case chi tiết — Giai đoạn 1 (MVP)

### UC-01 — So sánh chi phí theo số tiền thực nhận

| Mục | Nội dung |
|---|---|
| Mục tiêu | Người gửi biết kênh nào giúp người nhà nhận được nhiều VND nhất với cùng số tiền bỏ ra |
| Tác nhân | A1, A2 |
| Tiền điều kiện | Hành lang đã được bật (ví dụ JPY→VND); có tỷ giá thị trường còn hiệu lực |
| Kích hoạt | Người dùng mở trang chủ hoặc trang hành lang |
| Hậu điều kiện | Danh sách kết quả được hiển thị; lượt so sánh được ghi nhận ẩn danh để thống kê |

**Luồng chính**
1. Người dùng chọn hành lang (mặc định Nhật Bản). Hệ thống không đoán quốc gia từ IP.
2. Người dùng chọn chế độ **"Tôi gửi"** (nhập số ngoại tệ) hoặc **"Nhà tôi nhận"** (nhập số VND mong muốn), rồi nhập số tiền, ví dụ 100.000 JPY.
3. Hệ thống trả kết quả trong ≤ 1 giây, gồm:
   - Tỷ giá thị trường hiện tại kèm nguồn và giờ cập nhật.
   - Số VND tối đa có thể nhận theo tỷ giá thị trường (mốc chuẩn, chưa có phí) và số VND nếu đổi qua ngân hàng (Vietcombank).
   - Danh sách hãng **xếp theo thực nhận giảm dần**, mỗi hãng một thẻ. Thẻ lấy cách nộp/nhận lợi nhất của hãng; các cách khác nằm trong mục "N cách gửi khác". Mỗi thẻ hiển thị: logo, tên, nhãn giấy phép, **số VND thực nhận**, **tổng chi phí thực (VND)** = phí niêm yết + phí ẩn, tốc độ/ETA, phương thức nộp/nhận, ưu đãi (nếu có) và nút "Gửi với …".
   - Dòng đầu gắn nhãn "Nhận nhiều nhất". Mỗi dòng sau hiển thị "−X đ so với #1". Ở chế độ "Nhà tôi nhận", số lớn nhất trên thẻ là số ngoại tệ phải trả (đã gồm phí), nhãn dòng đầu là "Trả ít nhất", dòng sau hiển thị "Trả thêm X so với #1".
4. Người dùng có thể bật/tắt **"Áp dụng ưu đãi người mới"**. Khi bật, hệ thống tính lại theo ưu đãi phù hợp và ghi rõ "Chỉ áp dụng lần đầu".

**Luồng thay thế**
- 2a. Chế độ "Nhà tôi nhận": danh sách xếp theo **số ngoại tệ phải bỏ ra tăng dần**.
- 3a. Số tiền vượt hạn mức một lần của một kênh: kênh đó hiển thị ở cuối danh sách, mờ đi, kèm lý do "Vượt hạn mức 1 lần (tối đa …)". Nếu khoản tiền lớn, hiển thị gợi ý dùng công cụ chia luồng F12.
- 3b. Báo giá của kênh cũ hơn ngưỡng độ tươi: hiển thị nhãn "Cập nhật lúc … — có thể đã thay đổi" (BR-06).

**Ngoại lệ**
- E1. Số tiền không hợp lệ (≤ 0, quá lớn, ký tự lạ): báo lỗi ngay tại ô nhập, không gọi tính toán.
- E2. Không có tỷ giá thị trường còn hiệu lực: hiển thị kết quả theo số tiền thực nhận nhưng ẩn phần "phí ẩn", kèm thông báo "Tạm thời chưa có tỷ giá tham chiếu".
- E3. Không có kênh nào khớp bộ lọc: hiển thị "Không có kênh phù hợp" và gợi ý bỏ bớt bộ lọc.
- E4. Kênh có điều kiện riêng (ví dụ Wise tuyến Trung Quốc chỉ cho người không phải công dân Trung Quốc đại lục): hiển thị "Điều kiện: …" ngay trên thẻ.

**Quy tắc nghiệp vụ:** BR-01, BR-02, BR-03, BR-04, BR-05, BR-06, BR-07.

**Tiêu chí nghiệm thu**
- AC-01.1: Khi người dùng nhập 100.000 JPY ở chế độ "Tôi gửi" thì mọi kênh được xếp theo số VND thực nhận giảm dần, và tất cả được tính trên **cùng tổng số tiền bỏ ra là 100.000 JPY** (kể cả kênh thu phí cộng thêm).
- AC-01.2: Khi một kênh có phí 0 nhưng tỷ giá thấp hơn thị trường 1,5% thì dòng của kênh đó hiển thị "Phí 0đ · Phí ẩn qua tỷ giá: ~258.000đ (1,5%)" (với tỷ giá thị trường 172,00).
- AC-01.3: Khi người dùng đổi số tiền thì kết quả cập nhật trong ≤ 1 giây mà không tải lại trang.
- AC-01.4: Khi một kênh có vị trí tài trợ thì vị trí xếp hạng của kênh đó vẫn giống hệt khi không tài trợ, và thẻ tài trợ (nếu có) có nhãn "Tài trợ".
- AC-01.5: Khi người dùng bật "Áp dụng ưu đãi người mới" thì chỉ những kênh có ưu đãi còn hạn mới thay đổi kết quả, và có ghi chú điều kiện ưu đãi.
- AC-01.6: Khi người dùng chia sẻ URL trang kết quả thì người mở link thấy cùng tham số (hành lang, số tiền, bộ lọc), với dữ liệu tại thời điểm mở.
- AC-01.7: Khi hệ thống chưa thu thập được giá hợp lệ của hãng nào cho một hành lang thì trang nói rõ điều đó và vẫn hiện tỷ giá thị trường, không hiện số liệu mẫu.
- AC-01.8: Khi một hãng có nhiều cách nộp/nhận thì hãng đó chỉ xuất hiện trên một thẻ; nếu hai cách cho cùng số tiền thì cách về sớm hơn được đưa lên thẻ.

**Ví dụ minh họa** bằng số liệu giả định (tỷ giá thị trường giả định 1 JPY = 172,00 VND, gửi 100.000 JPY, mốc chuẩn 17.200.000đ):

| Hạng | Kênh | Phí niêm yết | Tỷ giá áp dụng | Thực nhận | Phí niêm yết quy VND | Phí ẩn tỷ giá | Tổng chi phí thực |
|---|---|---|---|---|---|---|---|
| 1 | App B | 980 JPY (trừ vào tiền gửi) | 171,30 | **16.962.126đ** | 168.560đ | 69.314đ | 237.874đ (1,38%) |
| 2 | App A | 0 JPY | 169,42 | 16.942.000đ | 0đ | 258.000đ | 258.000đ (1,50%) |
| 3 | App C | 1.500 JPY (trừ vào tiền gửi) | 171,90 | 16.932.150đ | 258.000đ | 9.850đ | 267.850đ (1,56%) |

→ App A "miễn phí" nhưng vẫn kém App B khoảng 20.000đ.

---

### UC-02 — Xem chi tiết bóc tách phí của một kênh

| Mục | Nội dung |
|---|---|
| Tác nhân | A1, A2 |
| Kích hoạt | Bấm "Chi tiết" trên một dòng kết quả |

**Luồng chính:** hệ thống mở bảng chi tiết gồm:
1. Số tiền bạn trả → Phí chuyển → Số tiền được quy đổi → Tỷ giá áp dụng (so với thị trường: −x,xx%) → Phí phía nhận (nếu có) → **Thực nhận**.
2. Câu tóm tắt dễ hiểu: *"Kênh này thu phí 980 JPY (~168.560đ) và áp tỷ giá thấp hơn thị trường 0,41% (~69.314đ). Tổng cộng bạn mất ~237.874đ so với tỷ giá thị trường."*
3. Hạn mức (tối thiểu/tối đa mỗi lần, mỗi ngày/tháng), giờ chốt giao dịch (cut-off), có xử lý cuối tuần hay không.
4. Nguồn dữ liệu và thời điểm cập nhật.

**AC**
- AC-02.1: Khi mở chi tiết thì tổng "phí niêm yết quy VND + phí ẩn tỷ giá + phí phía nhận" bằng đúng "tổng chi phí thực" (sai số làm tròn ≤ 1đ trên mỗi thành phần).
- AC-02.2: Khi tỷ giá của kênh cao hơn tỷ giá thị trường (markup âm, ví dụ đang có khuyến mãi) thì hiển thị "Tỷ giá tốt hơn thị trường x%" bằng màu xanh, không hiển thị là "phí".

---

### UC-03 — Lọc theo phương thức nộp, nhận và tốc độ

**Luồng chính**
1. Người dùng chọn một hoặc nhiều giá trị ở 3 nhóm bộ lọc:
   - **Nộp tiền:** Chuyển khoản ngân hàng · Thẻ ghi nợ/tín dụng · Tiền mặt tại cửa hàng tiện lợi (Lawson, 7-Eleven, FamilyMart…) · Tiền mặt tại ATM · Ví điện tử nước sở tại.
   - **Nhận tiền:** Tài khoản ngân hàng VN · Ví MoMo · Ví ZaloPay · Ví khác · Tiền mặt tại quầy · Giao tiền tận nhà.
   - **Tốc độ:** Tức thì (≤ 15 phút) · Trong ngày · 1–3 ngày làm việc.
2. Hệ thống lọc ngay, giữ nguyên thứ tự theo thực nhận và hiển thị số kênh bị ẩn ("Đã ẩn 4 kênh không phù hợp").
3. Phương thức chưa có hãng nào cung cấp trên hành lang đang chọn thì ô lọc bị **khóa** (xám, không bấm được), để người dùng không lọc ra danh sách rỗng.
4. Mỗi kênh hiển thị **ETA cụ thể theo thời điểm hiện tại**, ví dụ *"Gửi bây giờ (thứ Bảy 21:00 JST) → dự kiến về sáng thứ Hai"*.

**AC**
- AC-03.1: Khi chọn "Nhận qua MoMo" thì chỉ hiển thị các sản phẩm có phương thức chi trả MoMo.
- AC-03.2: Khi chọn nhiều giá trị trong cùng một nhóm thì hệ thống áp dụng logic HOẶC trong nhóm và VÀ giữa các nhóm.
- AC-03.3: Khi thời điểm hiện tại sau giờ chốt của kênh hoặc rơi vào ngày nghỉ (ở nước gửi hoặc ở VN) thì ETA tính sang ngày làm việc kế tiếp, và nhãn tốc độ hiển thị thêm cảnh báo "Cuối tuần/ngày lễ — chậm hơn bình thường".
- AC-03.4: Khi người dùng quay lại trang thì bộ lọc lần trước được giữ (lưu cục bộ trên thiết bị).
- AC-03.5: Khi người dùng đổi hành lang thì các ô lọc được khóa/mở lại theo những hãng có trên hành lang mới; ô đang được chọn thì không bị khóa, để người dùng bỏ chọn được.

---

### UC-04 — Xem biểu đồ biến động tỷ giá

**Luồng chính**
1. Người dùng mở tab "Biểu đồ" của hành lang.
2. Hệ thống hiển thị đường tỷ giá thị trường theo khung **7 ngày**, **30 ngày** (mặc định) hoặc **90 ngày**, kèm:
   - Đường trung bình của khung thời gian.
   - Giá trị cao nhất và thấp nhất trong khung.
   - Câu so sánh: *"Hôm nay 172,00 — cao hơn trung bình 30 ngày 0,8%"*.
3. Chạm vào biểu đồ để xem giá trị từng thời điểm.
4. (Tùy chọn) Bật lớp "Tỷ giá kênh tốt nhất" để thấy tỷ giá thực tế của kênh có thực nhận cao nhất theo thời gian.

**AC**
- AC-04.1: Khi chọn 7 hoặc 30 ngày thì hiển thị một điểm mỗi ngày (giá đóng cửa theo giờ VN); nếu nguồn có dữ liệu theo giờ thì khung 7 ngày hiển thị theo giờ.
- AC-04.2: Khi dữ liệu ngày nào đó bị thiếu thì biểu đồ không nối thẳng qua khoảng trống mà hiển thị đứt đoạn.
- AC-04.3: Khi hiển thị câu so sánh thì không được dùng từ mang tính dự báo ("sẽ tăng", "sẽ giảm").

---

### UC-05 — Xem hồ sơ nhà cung cấp & giấy phép

**Luồng chính:** trang hồ sơ gồm **cách nộp tiền mặt** (danh sách chuỗi cửa hàng tiện lợi/ATM hỗ trợ, khung giờ miễn phí phí ATM, dạng văn bản, thay cho tính năng bản đồ F19 đã loại), logo, tên pháp nhân, **nhãn "Có giấy phép"** (cơ quan cấp, số đăng ký, ngày kiểm tra gần nhất, đường dẫn tra cứu chính thức), các sản phẩm theo hành lang, hạn mức, phương thức nộp/nhận, hỗ trợ tiếng Việt (kênh, giờ), giấy tờ eKYC cần (dẫn tới F09), ưu đãi hiện hành, điểm đánh giá (HPT).

**AC**
- AC-05.1: Khi một nhà cung cấp chưa có giấy phép được kiểm chứng thì nhà cung cấp đó không xuất hiện trong kết quả so sánh và không có trang hồ sơ công khai (BR-02).
- AC-05.2: Khi giấy phép bị thu hồi hoặc hết hạn (do Data Ops cập nhật) thì nhà cung cấp bị ẩn khỏi so sánh trong ≤ 15 phút, và các cảnh báo/nhắc nhở liên quan hiển thị ghi chú.
- AC-05.3: Khi người dùng bấm vào số đăng ký thì mở trang tra cứu của cơ quan quản lý ở tab mới.

---

### UC-06 — Chuyển sang nhà cung cấp (click-out)
- Hệ thống mở website/deeplink của nhà cung cấp (mở app nếu đã cài, nếu không thì mở trang web/cửa hàng ứng dụng), ghi nhận click ẩn danh gắn với mã lượt so sánh.
- Trước khi chuyển, hiển thị nhắc nhanh: *"Tỷ giá có thể thay đổi. Hãy kiểm tra số tiền thực nhận trên app trước khi xác nhận."*
- **AC-06.1:** Khi bấm "Gửi với …" thì người dùng được chuyển trong ≤ 1 giây, và lượt click được ghi nhận kể cả khi trình duyệt chặn cookie bên thứ ba.

### UC-07 — Báo sai giá
- Người dùng chọn lý do (tỷ giá khác, phí khác, không còn hỗ trợ phương thức…), nhập số liệu thấy trên app và có thể đính kèm ảnh chụp màn hình.
- **AC-07.1:** Khi có ≥ 3 báo cáo cho cùng một sản phẩm trong 1 giờ thì hệ thống tự gắn nhãn "Đang kiểm tra lại" và tạo ticket ưu tiên cao cho Data Ops.

### UC-08 — Quản lý dữ liệu nhà cung cấp (Admin)
- Data Ops tạo/sửa nhà cung cấp, sản phẩm, biểu phí theo bậc, hạn mức, giờ chốt, giấy phép, link website; nhập tỷ giá thủ công; duyệt tỷ giá bị giữ lại; xem độ tươi dữ liệu từng kênh; xử lý báo sai giá.
- **AC-08.1:** Khi lưu biểu phí mới thì bắt buộc nhập ngày hiệu lực, và hệ thống giữ lịch sử phiên bản (ai sửa, lúc nào, giá trị trước/sau).
- **AC-08.2:** Khi tỷ giá nhập tay lệch hơn 5% so với tỷ giá thị trường thì yêu cầu người thứ hai duyệt (maker–checker).

---

## 5. Yêu cầu người dùng — các mức P2, P3 và HPT

Mỗi tính năng được mô tả bằng user story và tiêu chí nghiệm thu. Đặc tả kỹ thuật chi tiết nằm trong SRS.

### F04 — Gợi ý "Gửi ngay hay chờ thêm" (UC-09) · **P2**
> *Là người gửi, tôi muốn biết tỷ giá hôm nay đang cao hay thấp so với gần đây, để quyết định gửi luôn hay chờ thêm vài ngày.*
- Nhãn 5 mức dựa trên vị trí phân vị của tỷ giá hôm nay trong 30 ngày (và 90 ngày): **Rất tốt · Tốt · Trung bình · Kém · Rất kém** (diễn giải từ góc nhìn người gửi: 1 đơn vị ngoại tệ đổi được nhiều VND hơn là tốt).
- Câu mô tả, ví dụ: *"Tỷ giá hôm nay cao hơn 85% số ngày trong 30 ngày qua."* / *"Đang thấp hơn trung bình tháng ~1,2%, nếu chưa gấp có thể cân nhắc chờ."*
- AC-09.1: Khi hiển thị nhãn thì luôn có dòng miễn trừ *"Dựa trên dữ liệu quá khứ, không phải dự báo. Tỷ giá có thể tiếp tục biến động."*
- AC-09.2: Khi dữ liệu có ít hơn 20 ngày trong 30 ngày gần nhất thì không hiển thị nhãn.

### AUTH — Đăng ký/đăng nhập (UC-10) · **P2**
- Đăng nhập bằng **Google** hoặc **mã OTP qua email**. Không bắt buộc số điện thoại. (Facebook, Zalo, LINE, Apple: HPT.)
- AC-10.1: Khi khách đã có lịch sử so sánh/bộ lọc trên thiết bị rồi đăng nhập thì các thiết lập đó được giữ lại.
- AC-10.2: Khi người dùng chọn "Xóa tài khoản" thì toàn bộ dữ liệu cá nhân bị xóa hoặc ẩn danh hóa trong ≤ 30 ngày, và người dùng nhận xác nhận.

### NTF — Liên kết kênh thông báo (UC-11) · **P2**
> *Tôi muốn nhận báo tỷ giá qua Zalo/LINE/Telegram/Messenger mà không phải cài thêm app.*
- **Trong đồ án:** người dùng bấm "Kết nối Telegram" → mở chat với bot Wischeck qua deeplink có mã liên kết → bấm Bắt đầu → tài khoản được liên kết. Email là kênh thứ hai (đã xác minh khi đăng nhập).
- **HPT:** LINE OA, Zalo OA/ZNS, Messenger (cần tài khoản doanh nghiệp, phí gửi tin hoặc duyệt app). Không dùng Web Push (trên iPhone đòi cài web vào màn hình chính).
- AC-11.1: Khi liên kết thành công thì bot gửi tin xác nhận trong ≤ 10 giây và trang cài đặt hiển thị trạng thái "Đã kết nối".
- AC-11.2: Khi người dùng chặn bot hoặc bỏ quan tâm OA thì kênh chuyển sang "Mất kết nối", và hệ thống dùng kênh dự phòng nếu người dùng đã bật.
- AC-11.3 (HPT): Khi một kênh có giới hạn chính sách (ví dụ khung 24 giờ của Messenger) thì UI ghi rõ hạn chế đó lúc kết nối.

### F05 — Cảnh báo tỷ giá (UC-12) · **P2**
> *Báo cho tôi khi 1 Yên ≥ 172 VNĐ.*
- Loại cảnh báo:
  1. **Ngưỡng tỷ giá thị trường** (≥ hoặc ≤ X).
  2. **Ngưỡng thực nhận:** "Khi gửi 100.000 JPY mà nhận ≥ 17.300.000đ ở bất kỳ kênh nào (hoặc ở kênh tôi chọn)".
  3. **Biến động:** tăng/giảm ≥ x% trong 24 giờ.
  4. **Nhãn xu hướng:** khi F04 chuyển sang "Rất tốt".
- Tối đa 10 cảnh báo đang hoạt động cho mỗi người dùng. Chọn 1 hoặc nhiều kênh nhận; chọn chế độ "1 lần" hoặc "lặp lại" (giãn cách tối thiểu 24 giờ); chọn khung giờ im lặng.
- Nội dung tin: tỷ giá hiện tại, kênh tốt nhất và số VND thực nhận với số tiền thường gửi, link mở thẳng trang so sánh.
- AC-12.1: Khi tỷ giá chạm ngưỡng thì tin được gửi trong ≤ 5 phút kể từ khi hệ thống ghi nhận tỷ giá.
- AC-12.2: Khi tỷ giá dao động quanh ngưỡng thì không gửi lặp lại trong thời gian giãn cách (có vùng đệm, xem SRS BR-12).
- AC-12.3: Khi tin rơi vào khung giờ im lặng thì được dời tới hết khung, trừ khi điều kiện không còn đúng lúc đó.
- AC-12.4: Khi người dùng trả lời "TẮT" trong chat (hoặc bấm nút trong tin) thì cảnh báo đó tạm dừng.

### F06 — Tổng hợp ưu đãi (UC-13) · **P3**
- Ưu đãi đến từ hai nguồn: quản trị viên nhập tay, hoặc hệ thống tự đọc trên trang của hãng khi lấy tỷ giá (hiện có Cross, tuyến Hàn Quốc).
- Danh sách ưu đãi theo hành lang và nhà cung cấp: miễn phí lần đầu, cộng thêm tỷ giá, hoàn tiền, giới thiệu bạn bè. Mỗi ưu đãi có điều kiện, ngày hết hạn, mã (nếu có), nút sao chép, nguồn.
- Bộ lọc "Dành cho người mới" và "Mọi người dùng".
- AC-13.1: Khi ưu đãi hết hạn thì tự ẩn và không được áp dụng trong F01.
- AC-13.2: Khi người dùng báo "Mã không dùng được" ≥ 3 lần trong 24 giờ thì ưu đãi được gắn nhãn "Đang xác minh".
- AC-13.3: Khi hãng gỡ ưu đãi khỏi trang của họ thì ưu đãi tự đọc ngừng áp dụng ở lượt thu thập kế tiếp. Ưu đãi quản trị viên đã tắt thì hệ thống không tự bật lại.

### F07 — Nhắc gửi định kỳ & gợi ý ngày gửi (UC-14) · **P3**
> *Tôi nhận lương ngày 25, nhắc tôi gửi 100.000 yên mỗi tháng và cho tôi biết hôm nay có lời hơn hôm qua không.*
- Người dùng đặt: ngày lĩnh lương (hoặc chọn mặc định phổ biến của quốc gia), số tiền thường gửi, kênh nhận thông báo, cửa sổ gửi (ví dụ từ ngày 25 đến ngày 28).
- Trong cửa sổ gửi, mỗi ngày gửi 1 tin: *"Gửi hôm nay lời hơn hôm qua khoảng 180.000đ (kênh tốt nhất: App B, nhận 16.962.000đ)"* cùng nhãn F04.
- AC-14.1: Khi ngày lĩnh lương rơi vào cuối tuần/ngày lễ thì hệ thống lùi về ngày làm việc trước đó (cấu hình theo quốc gia) [CẦN XÁC NHẬN tập quán từng nước].
- AC-14.2: Khi người dùng đánh dấu "Đã gửi tháng này" thì ngừng nhắc đến kỳ sau, và (HPT) tạo bản nháp nhật ký F15.

### F11 — Gộp đơn và gửi lẻ (UC-15) · **P2**
- Nhập tổng số tiền dự định gửi trong 1 quý hoặc 1 năm → hệ thống so sánh các phương án gửi mỗi tháng, 2 tháng/lần, mỗi quý (dùng kênh tốt nhất cho từng mức tiền).
- Ví dụ: tổng 1.200.000 JPY/năm qua App B. Gửi hằng tháng mất ~2.854.000đ chi phí; gửi 2 tháng/lần mất ~1.847.000đ → **tiết kiệm ~1.007.000đ/năm** (giả định tỷ giá không đổi).
- AC-15.1: Khi hiển thị kết quả thì luôn kèm lưu ý *"Giả định tỷ giá không đổi. Gửi thưa hơn nghĩa là người nhà nhận tiền thưa hơn và bạn chịu rủi ro tỷ giá trong thời gian giữ tiền."*

### F13 — Phiếu so sánh gửi người nhà (UC-16) · **P2**
- Nút "Gửi cho người nhà" trên trang kết quả → tạo ảnh (PNG, tỷ lệ 4:5) gồm: số tiền gửi, kênh chọn, phí, tỷ giá, **thực nhận**, ETA ("Dự kiến về trước 10:00 thứ Hai 21/06"), so sánh với kênh tốt thứ 2, mã QR/link mở lại so sánh.
- Chia sẻ trực tiếp qua Web Share API (Zalo, Messenger, LINE) hoặc tải ảnh về.
- AC-16.1: Khi tạo phiếu thì ảnh sinh trong ≤ 3 giây, chữ tiếng Việt có dấu hiển thị đúng, và cỡ chữ đọc được trên điện thoại (≥ 28px trên ảnh rộng 1080px).
- AC-16.2: Khi tạo phiếu thì phiếu không chứa thông tin cá nhân nào nếu người dùng không tự nhập (tên người nhận là tùy chọn).

### F20 — Quy đổi lương & tăng ca (UC-17) · **P2**
- Nhập lương giờ, số giờ tăng ca theo loại (thường, đêm, ngày nghỉ) hoặc tiền thưởng → hệ thống tính số tiền gộp theo hệ số mặc định của từng quốc gia (cho phép sửa) → quy ra VND theo tỷ giá thị trường và theo kênh tốt nhất sau phí.
- AC-17.1: Khi hiển thị kết quả thì ghi rõ *"Số tiền trước thuế và bảo hiểm, chỉ mang tính tham khảo"*, và hệ số mặc định có nguồn tham chiếu [CẦN XÁC NHẬN hệ số theo luật lao động từng nước].

### F08 — Đánh giá có xác minh (UC-18, UC-19) · **HPT**
> *Tôi muốn biết app này có hay bị khóa tài khoản, bị hỏi giấy tờ, cuối tuần có về tiền không — từ người đã dùng thật.*
- Biểu mẫu ngắn (≤ 60 giây): điểm tổng (1–5 sao); thời gian tiền về thực tế; có bị yêu cầu giấy tờ bổ sung không; có bị khóa/tạm giữ tài khoản không; CSKH tiếng Việt (có/không, nhanh/chậm); cuối tuần có về tiền không; nhận xét ≤ 500 ký tự.
- **Xác minh:** tải ảnh biên lai/lịch sử giao dịch → hệ thống đọc tự động (OCR) nhà cung cấp và ngày → che thông tin cá nhân → kiểm duyệt viên duyệt → gắn huy hiệu "Đã xác minh giao dịch". Ảnh gốc bị xóa sau khi duyệt.
- Trang hồ sơ hiển thị chỉ số tổng hợp: *"23% người dùng từng bị yêu cầu giấy tờ bổ sung"*, *"Thời gian về tiền trung vị: 12 phút"* (chỉ hiển thị khi có ≥ 5 đánh giá).
- Mặc định ưu tiên đánh giá đã xác minh. Đối tác được phản hồi công khai.
- AC-18.1: Khi người dùng gửi đánh giá thứ 2 cho cùng nhà cung cấp trong vòng 30 ngày thì hệ thống chặn và gợi ý sửa đánh giá cũ.
- AC-18.2: Khi nội dung chứa số điện thoại, số tài khoản hoặc link thì hệ thống tự che và đưa vào hàng chờ kiểm duyệt.
- AC-19.1: Khi kiểm duyệt viên từ chối thì người viết nhận lý do theo danh mục chuẩn.

### F09 — Hướng dẫn eKYC & tránh lỗi (UC-20) · **P3**
- Hướng dẫn từng bước bằng tiếng Việt cho mỗi nhà cung cấp × quốc gia: giấy tờ cần (thẻ ngoại kiều 在留カード, giấy thông báo/thẻ My Number ở Nhật; thẻ đăng ký người nước ngoài ở Hàn; thẻ cư trú ARC ở Đài…), ảnh minh họa đúng/sai, lỗi thường gặp (lóa sáng, mất góc, tên không khớp thứ tự họ tên), thời gian duyệt trung bình, mẹo.
- Có bản dịch song ngữ cho các thuật ngữ tiếng Nhật/Hàn/Trung xuất hiện trong app.
- AC-20.1: Khi hướng dẫn được cập nhật thì hiển thị "Cập nhật ngày …"; hướng dẫn quá 6 tháng chưa rà soát thì tự gắn nhãn "Có thể đã cũ".

### F16 — Máy kiểm tra hồ sơ gửi tiền (UC-21) · **HPT**
- Người dùng chọn quốc gia, nhà cung cấp (tùy chọn), số tiền và mục đích (trợ cấp gia đình, trả nợ, tiết kiệm, mua đất/xây nhà, học phí, chữa bệnh) → hệ thống trả danh sách giấy tờ nên chuẩn bị (ví dụ bảng lương, sao kê ngân hàng, hợp đồng lao động, giấy tờ chứng minh mục đích), kèm mức độ (bắt buộc/thường được hỏi/nên có), mẹo và hạn mức tham khảo.
- AC-21.1: Khi kết quả hiển thị thì có ghi chú *"Danh sách tham khảo; nhà cung cấp có thể yêu cầu thêm theo quy định chống rửa tiền."*

### F18 — Kiểm tra lừa đảo & giấy phép (UC-22) · **P3**
- Người dùng dán tên fanpage/URL, tên công ty, số điện thoại hoặc số tài khoản nhận tiền → hệ thống trả:
  - 🟢 **Có trong danh sách được cấp phép** (kèm cơ quan cấp và số đăng ký), hoặc
  - 🟡 **Không tìm thấy trong danh sách được cấp phép** — cần thận trọng, kèm giải thích rủi ro của kênh không phép, hoặc
  - 🔴 **Có cảnh báo** từ cơ quan chức năng (kèm nguồn) hoặc có *n* báo cáo từ cộng đồng (ghi rõ "chưa xác minh" nếu chưa được kiểm chứng).
- Kèm nội dung giáo dục: các chiêu lừa phổ biến (tỷ giá cao bất thường, yêu cầu chuyển cho cá nhân, tài khoản VN nhận tiền bẩn bị phong tỏa…), và gợi ý kênh hợp pháp thay thế.
- Người dùng có thể báo cáo một kênh đáng ngờ.
- AC-22.1: Khi kết quả là 🔴 dựa trên báo cáo cộng đồng thì không hiển thị danh tính người báo cáo, và không dùng câu khẳng định "đây là lừa đảo".
- AC-22.2: Khi người dùng nhập số tài khoản thì hệ thống chỉ lưu dạng băm (hash) phục vụ đối chiếu, không lưu nguyên văn cho mục đích khác.

### F21 — Hỏi đáp cộng đồng (UC-23) · **HPT**
- Chuyên mục theo thị trường: Nhật · Hàn · Đài · Âu–Mỹ. Có thẻ chủ đề (eKYC, hạn mức, thuế, khóa tài khoản…), bình chọn câu trả lời hữu ích, đánh dấu "Đã giải quyết".
- Tài khoản mới (< 7 ngày) đăng bài phải qua kiểm duyệt trước. Có bộ lọc quảng cáo chuyển tiền "tay ba".
- AC-23.1: Khi bài viết chứa số tài khoản/số điện thoại kèm từ khóa mời chào đổi tiền thì bài bị giữ lại chờ kiểm duyệt.

### F12 — Tối ưu chia luồng (UC-24) · **P2**
> *Tôi cần gửi 2.000.000 yên xây nhà. Gửi một kênh hay chia làm hai kênh thì nhà nhận được nhiều hơn?*
- Hệ thống đề xuất tối đa 3 phương án: 1 kênh / chia 2 kênh / chia 3 kênh (tối đa), ghi rõ số tiền từng phần, thực nhận từng phần, tổng thực nhận và chênh lệch so với gửi 1 kênh. Có tính đến hạn mức mỗi lần/ngày/tháng, phí bậc thang và ưu đãi người mới (nếu người dùng chọn).
- Chỉ đề xuất chia khi lợi ích ≥ max(50.000đ; 0,1% số tiền).
- AC-24.1: Khi có phương án chia thì hiển thị cảnh báo về giấy tờ chứng minh nguồn tiền (dẫn tới F16), và lưu ý *"Không chia nhỏ giao dịch nhằm né quy định báo cáo"*.

### F14 — Theo dõi cho người nhận (UC-25, UC-26) · **P3**
- Sau khi gửi, người dùng nhập: kênh đã dùng, thời điểm gửi, (tùy chọn) số VND dự kiến và tên gọi người nhận → nhận link tạm thời (mặc định hết hạn sau 7 ngày) để gửi qua Zalo.
- Người nhận mở link (không cần tài khoản) và thấy dòng thời gian: *Đã gửi (thứ Bảy 21:00 giờ Nhật) → Đang xử lý → Dự kiến về: sáng thứ Hai 21/06*, kèm giải thích (*"Hôm nay thứ Bảy, kênh này thường giải ngân vào sáng thứ Hai"*) và nút **"Đã nhận được tiền"** để báo lại cho người gửi.
- AC-25.1: Khi tạo link thì trang người nhận ghi rõ *"Thời gian ước tính, không phải trạng thái thật từ nhà cung cấp"* (trừ khi sau này có tích hợp trạng thái thật).
- AC-26.1: Khi người nhận bấm "Đã nhận được tiền" thì người gửi nhận thông báo qua kênh đã liên kết.
- AC-26.2: Khi link hết hạn hoặc bị người gửi thu hồi thì trang hiển thị "Link đã hết hạn" và không lộ thông tin nào.

### F15 — Nhật ký gửi tiền & hồ sơ thuế (UC-27) · **HPT**
- Ghi nhật ký từng lần gửi (ngày, kênh, số tiền gửi, số VND nhận, người nhận là người phụ thuộc nào), đính kèm biên lai; tự gợi ý từ nhắc nhở F07 và phiếu F13.
- **Với Nhật:** theo dõi tổng tiền đã gửi trong năm cho từng người phụ thuộc ở nước ngoài, so với ngưỡng áp dụng (ví dụ quy định từ 2023: người phụ thuộc 30–69 tuổi ở nước ngoài thường cần được gửi ≥ 380.000 JPY/năm để được tính, trừ một số trường hợp) [CẦN XÁC NHẬN với chuyên gia thuế]; nhắc hạn nộp giấy tờ 年末調整 (cuối năm, qua công ty) và 確定申告 (khoảng giữa tháng 2 đến giữa tháng 3); hướng dẫn xuất biên lai hợp lệ (送金関係書類) từ từng app.
- Xuất PDF/CSV tổng hợp theo năm.
- AC-27.1: Khi tổng tiền gửi cho một người phụ thuộc thuộc nhóm tuổi áp dụng còn thấp hơn ngưỡng vào tháng 10 thì hệ thống nhắc người dùng.
- AC-27.2: Khi xuất báo cáo thì báo cáo có ghi chú rằng nó không thay thế chứng từ gốc của nhà cung cấp.

### Cổng đối tác trên web (UC-30) · **HPT**
- Đại diện nhà cung cấp được Admin cấp tài khoản vai trò `PARTNER`, chỉ thấy dữ liệu của nhà cung cấp mình. Họ có thể: phản hồi công khai đánh giá, đề xuất cập nhật biểu phí/ưu đãi (vào hàng chờ Data Ops duyệt), xem thống kê lượt hiển thị và click-out.
- Nếu đối tác có feed dữ liệu tỷ giá/phí, Wischeck **chủ động kéo về** bằng worker; không mở endpoint để đối tác đẩy dữ liệu vào.
- AC-30.1: Khi đối tác đề xuất biểu phí mới thì đề xuất chỉ được xuất bản sau khi Data Ops duyệt.
- AC-30.2: Khi dữ liệu từ feed đối tác lệch hơn 5% so với tỷ giá thị trường thì dữ liệu bị giữ lại chờ duyệt và không xuất bản.

---

## 6. Yêu cầu chung về trải nghiệm

| Mã | Yêu cầu |
|---|---|
| UX-01 | Ngôn ngữ chính là tiếng Việt, câu chữ đơn giản, tránh thuật ngữ tài chính; nếu bắt buộc dùng thì có giải thích (biểu tượng ⓘ) |
| UX-02 | Thiết kế ưu tiên điện thoại (mobile-first); dùng tốt trên Android tầm trung và mạng 4G yếu |
| UX-03 | Hoạt động tốt trong trình duyệt tích hợp của Zalo, Messenger, LINE, Facebook |
| UX-04 | Định dạng số kiểu Việt Nam: 17.200.000đ; 100.000 ¥; tỷ giá 172,00 |
| UX-05 | Hiển thị đồng thời giờ địa phương của người gửi và giờ Việt Nam ở mọi chỗ có thời gian (ETA, cập nhật) |
| UX-06 | Cỡ chữ tối thiểu 16px, vùng chạm ≥ 44×44px, độ tương phản WCAG AA |
| UX-07 | Sản phẩm là web app: mọi tính năng dùng đầy đủ trên trình duyệt (kể cả in-app browser), không cần cài đặt, không đòi quyền vị trí hay quyền thông báo của trình duyệt |
| UX-08 | Mọi con số tiền tệ có ghi nguồn và thời điểm cập nhật trong vòng 1 lần chạm |

---

## 7. Giả định & phụ thuộc
1. Có đủ hãng công bố phí và tỷ giá trên trang công khai mà điều khoản cho phép đọc tự động. Hiện có 3 hãng tuyến Nhật, 2 hãng tuyến Hàn, 1 hãng tuyến Trung Quốc; nhiều hãng khác bị loại vì điều khoản hoặc chặn bot ([README](../README.md#nguồn-dữ-liệu)).
2. Có nguồn tỷ giá thị trường miễn phí bao gồm VND (cập nhật ít nhất hằng ngày).
3. Telegram Bot và dịch vụ email free tier đủ cho quy mô thử nghiệm.
4. Các nội dung hướng dẫn (F09) chỉ mang tính tham khảo; các tính năng cần chuyên gia duyệt (thuế, hồ sơ) thuộc HPT.
5. Người dùng chấp nhận "thực nhận" là **ước tính**, và số liệu trên app của nhà cung cấp lúc xác nhận giao dịch mới là số cuối cùng.

## 8. Phê duyệt

| Vai trò | Họ tên | Ngày | Chữ ký |
|---|---|---|---|
| Sinh viên thực hiện | | | |
| Giảng viên hướng dẫn | | | |
