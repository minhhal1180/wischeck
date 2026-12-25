# WISCHECK — SƠ ĐỒ HOẠT ĐỘNG (STATE DIAGRAM)

| Thuộc tính | Giá trị |
|---|---|
| Ngày | 25/12/2026, đối chiếu với mã nguồn bản `v0.6.0` |
| Phạm vi | Cách hệ thống **đang chạy**, không vẽ phần mới có trong kế hoạch |
| Tài liệu liên quan | [03-SRS.md](03-SRS.md) (yêu cầu, quy tắc BR) · [04-API.md](04-API.md) (đường dẫn) · [deploy/README.md](../deploy/README.md) (vận hành) |

**Cách đọc:** mỗi hộp là một trạng thái, mũi tên là sự kiện làm đổi trạng thái. Chấm đen là điểm bắt đầu, chấm có viền là điểm kết thúc, hình thoi là chỗ rẽ nhánh. Chữ IN HOA như `PUBLISHED` là giá trị lưu trong CSDL.

| Nhóm | Sơ đồ |
|---|---|
| Toàn hệ thống | [1. Tổng quan](#1-tổng-quan-hệ-thống) |
| So sánh | [2. Hành trình người gửi](#2-hành-trình-người-gửi-tiền) · [3. Xử lý một lượt so sánh](#3-xử-lý-một-lượt-so-sánh) · [4. Ước tính giờ tiền về](#4-ước-tính-giờ-tiền-về) |
| Dữ liệu | [5. Vòng thu thập mỗi giờ](#5-vòng-thu-thập-mỗi-giờ) · [6. Đọc trang của một hãng](#6-đọc-trang-của-một-hãng) · [7. Tỷ giá của hãng](#7-vòng-đời-một-tỷ-giá-của-hãng) · [8. Hãng và giấy phép](#8-hãng-và-giấy-phép) · [9. Báo sai giá](#9-báo-sai-giá) · [10. Ưu đãi](#10-ưu-đãi) |
| Tài khoản | [11. Đăng nhập](#11-đăng-nhập-và-phiên) · [12. Cảnh báo tỷ giá](#12-cảnh-báo-tỷ-giá) · [13. Nhắc gửi tiền](#13-nhắc-gửi-tiền-hằng-tháng) · [14. Gửi thông báo](#14-gửi-thông-báo) · [15. Link người nhận](#15-link-theo-dõi-cho-người-nhận) |
| Vận hành | [16. Phát hành](#16-phát-hành-phiên-bản-mới) |

---

## 1. Tổng quan hệ thống

Wischeck là một tiến trình duy nhất. Khi đang chạy, web và các việc nền hoạt động song song (các vùng ngăn bằng nét đứt).

```mermaid
stateDiagram-v2
    state "Khởi động" as KhoiDong {
        state "Đọc cấu hình" as CauHinh
        state "Kết nối PostgreSQL" as KetNoi
        state "Chạy migration" as Migration
        state "Bật việc nền, mở cổng web" as MoCong
        [*] --> CauHinh
        CauHinh --> KetNoi
        KetNoi --> Migration
        Migration --> MoCong
        MoCong --> [*]
    }
    state "Đang chạy" as DangChay {
        state "Chờ yêu cầu" as ChoYeuCau
        state "Xử lý trang hoặc API" as XuLy
        [*] --> ChoYeuCau
        ChoYeuCau --> XuLy : có yêu cầu
        XuLy --> ChoYeuCau : trả kết quả
        --
        state "Chờ tới giờ" as ChoGio
        state "Thu thập và xét cảnh báo" as ThuThap
        [*] --> ThuThap
        ThuThap --> ChoGio : xong lượt
        ChoGio --> ThuThap : mỗi 60 phút
        --
        state "Chờ việc nhắc" as ChoNhac
        state "Xét nhắc gửi tiền" as XetNhac
        [*] --> XetNhac
        XetNhac --> ChoNhac : xong lượt
        ChoNhac --> XetNhac : mỗi 15 phút
        --
        state "Chờ hàng đợi" as ChoHang
        state "Gửi thông báo" as GuiTin
        [*] --> GuiTin
        GuiTin --> ChoHang : xong lượt
        ChoHang --> GuiTin : mỗi 10 giây
    }
    state "Đã thoát vì lỗi" as Loi
    [*] --> KhoiDong
    KhoiDong --> DangChay : thành công
    KhoiDong --> Loi : lỗi cấu hình hoặc CSDL
    DangChay --> Loi : tiến trình hỏng
    Loi --> KhoiDong : systemd chạy lại sau 5 giây
    DangChay --> [*] : quản trị dừng dịch vụ
```

Ngoài ra có một việc dọn ảnh phiếu cũ quá 30 ngày, chạy mỗi ngày. Xét cảnh báo, xét nhắc gửi và bot Telegram chỉ chạy khi `ACCOUNTS_ENABLED=true` (mặc định tắt từ `v0.6.0`).

## 2. Hành trình người gửi tiền

```mermaid
stateDiagram-v2
    state "Xem kết quả mặc định" as MacDinh
    state "Đang tính lại" as TinhLai
    state "Xem danh sách hãng" as DanhSach
    state "Không có kênh phù hợp" as Trong
    state "Báo lỗi số tiền" as LoiTien
    state "Xem các cách gửi khác" as CachKhac
    state "Phiếu gửi người nhà" as Phieu
    state "Form báo sai giá" as BaoSai
    state "Hồ sơ và giấy phép" as HoSo
    state "Trang của hãng" as TrangHang

    [*] --> MacDinh : mở wischeck.tech
    MacDinh --> TinhLai : đổi tuyến, số tiền, bộ lọc
    TinhLai --> DanhSach : có kết quả
    TinhLai --> Trong : bộ lọc loại hết
    TinhLai --> LoiTien : số tiền sai
    Trong --> MacDinh : bỏ bớt bộ lọc
    LoiTien --> MacDinh : nhập lại
    DanhSach --> TinhLai : đổi lựa chọn
    DanhSach --> CachKhac : mở ra
    CachKhac --> DanhSach : đóng lại
    DanhSach --> Phieu : bấm "Gửi người nhà"
    DanhSach --> BaoSai : bấm "Báo sai giá"
    DanhSach --> HoSo : bấm tên hãng
    DanhSach --> TrangHang : bấm "Gửi với ..."
    Phieu --> [*] : chia sẻ hoặc tải ảnh
    BaoSai --> [*] : đã gửi báo cáo
    TrangHang --> [*] : chuyển tiền trên trang của hãng
```

Wischeck không giữ tiền và không thực hiện giao dịch. Khi bấm "Gửi với …", hệ thống chỉ ghi lại lượt bấm rồi chuyển sang trang của hãng.

## 3. Xử lý một lượt so sánh

```mermaid
stateDiagram-v2
    state "Kiểm tra tần suất" as TanSuat
    state "Tìm trong cache" as Cache
    state "Kiểm tra tuyến và số tiền" as KiemTra
    state "Nạp sản phẩm của tuyến" as Nap
    state "Loại dữ liệu không dùng được" as Loai
    state "Áp bộ lọc và ước tính giờ về" as Loc
    state "Tính số tiền thực nhận" as Tinh
    state "Có tỷ giá thị trường còn mới?" as CoMid
    state "Tính phí ẩn" as PhiAn
    state "Ẩn phần phí ẩn" as KhongPhiAn
    state "Xếp hạng" as XepHang
    state "Lưu cache" as LuuCache
    state "Tạo mã và ghi lượt so sánh" as Ghi
    state "Gom mỗi hãng một thẻ" as Gom
    state dang <<choice>>

    [*] --> TanSuat
    TanSuat --> [*] : quá giới hạn, trả 429
    TanSuat --> Cache : được phép
    Cache --> Ghi : có sẵn trong 60 giây
    Cache --> KiemTra : chưa có
    KiemTra --> [*] : không hợp lệ, báo lỗi
    KiemTra --> Nap : hợp lệ
    Nap --> Loai
    Loai --> Loc : còn giấy phép, đủ phí và tỷ giá, chưa quá 7 ngày
    Loc --> Tinh
    Tinh --> CoMid
    CoMid --> PhiAn : có, chưa quá 36 giờ
    CoMid --> KhongPhiAn : không có hoặc đã cũ
    PhiAn --> XepHang
    KhongPhiAn --> XepHang
    XepHang --> LuuCache
    LuuCache --> Ghi
    Ghi --> dang
    dang --> Gom : trang web
    dang --> [*] : API, trả danh sách phẳng
    Gom --> [*] : trả trang hoặc phần kết quả
```

- **Chế độ "Tôi gửi"** xếp theo số VND nhận được, nhiều nhất lên đầu. **"Nhà tôi nhận"** xếp theo số ngoại tệ phải trả, ít nhất lên đầu. Kênh không nhận được số tiền đó (ví dụ vượt hạn mức) xếp cuối, kèm lý do.
- **Cache bị xóa ngay** khi có dữ liệu giá mới, khi quản trị viên lưu thay đổi, hoặc khi một sản phẩm bị gắn nhãn "Đang kiểm tra lại".
- **Giới hạn mặc định** mỗi địa chỉ IP: 60 lượt tính toán và 600 lượt xem trang mỗi phút.

## 4. Ước tính giờ tiền về

```mermaid
stateDiagram-v2
    state nghi <<choice>>
    state chot <<choice>>
    state vn <<choice>>
    state "Xử lý ngay" as Ngay
    state "Chờ ngày xử lý kế tiếp" as ChoXuLy
    state "Cộng thời gian xử lý của hãng" as CongGio
    state "Chờ giờ mở cửa ở Việt Nam" as ChoVN
    state "Có giờ dự kiến" as DuKien
    state "Tức thì" as TucThi
    state "Trong ngày" as TrongNgay
    state "1–3 ngày" as NhieuNgay

    [*] --> nghi : gửi lệnh
    nghi --> ChoXuLy : hãng nghỉ cuối tuần hoặc lễ nước gửi
    nghi --> chot : hãng làm việc
    chot --> ChoXuLy : qua giờ chốt
    chot --> Ngay : trước giờ chốt
    Ngay --> CongGio
    ChoXuLy --> CongGio
    CongGio --> vn
    vn --> DuKien : trong giờ giải ngân, hoặc giải ngân 24/7
    vn --> ChoVN : ngoài giờ, cuối tuần, lễ Việt Nam
    ChoVN --> DuKien
    DuKien --> TucThi : trong 15 phút
    DuKien --> TrongNgay : cùng ngày, giờ Việt Nam
    DuKien --> NhieuNgay : sang ngày khác
    TucThi --> [*]
    TrongNgay --> [*]
    NhieuNgay --> [*]
```

Vì xét theo ngày, khoản gửi buổi tối và về lúc 01:00 sáng hôm sau cũng nhận nhãn "1–3 ngày". Danh sách ngày lễ mới có Việt Nam và Nhật Bản; Hàn Quốc và Trung Quốc chưa có.

## 5. Vòng thu thập mỗi giờ

Các bước chạy lần lượt. Một nguồn lỗi thì ghi log và đi tiếp, không chặn nguồn khác.

```mermaid
stateDiagram-v2
    state "Chờ 60 phút" as Cho
    state "Tỷ giá thị trường" as TyGia {
        state "open.er-api.com" as Chinh
        state "currency-api (dự phòng)" as DuPhong
        state "Lưu tỷ giá, cập nhật giá theo ngày" as LuuMid
        state "Bỏ qua cặp tiền này" as BoQua
        [*] --> Chinh
        Chinh --> LuuMid : đọc được
        Chinh --> DuPhong : lỗi
        DuPhong --> LuuMid : đọc được
        DuPhong --> BoQua : lỗi
        LuuMid --> [*]
        BoQua --> [*]
    }
    state "Bù lịch sử 90 ngày" as BuLichSu
    state "Nguồn của các hãng" as Nguon {
        state "Wise (API công khai)" as Wise
        state "Vietcombank (mốc tham khảo)" as VCB
        state "DCOM" as Dcom
        state "Brastel" as Brastel
        state "E9pay" as E9
        state "Cross" as Cross
        [*] --> Wise
        Wise --> VCB
        VCB --> Dcom
        Dcom --> Brastel
        Brastel --> E9
        E9 --> Cross
        Cross --> [*]
    }
    state "Xét cảnh báo tỷ giá" as CanhBao

    [*] --> TyGia : vừa khởi động
    TyGia --> BuLichSu : tuyến có dưới 20 điểm lịch sử
    TyGia --> Nguon : đã đủ lịch sử
    BuLichSu --> Nguon
    Nguon --> CanhBao
    CanhBao --> Cho
    Cho --> TyGia : tới giờ
```

Ở chế độ demo, bước "Nguồn của các hãng" được bỏ qua vì dùng dữ liệu mẫu.

## 6. Đọc trang của một hãng

Áp dụng cho DCOM, Brastel, E9pay và Cross. Hai yêu cầu liên tiếp tới cùng một hãng cách nhau ít nhất 10 giây.

```mermaid
stateDiagram-v2
    state "Kiểm tra được phép gọi" as DuocGoi
    state "Đọc robots.txt" as Robots
    state "Vào từ trang chủ" as TrangChu
    state "Đọc trang tỷ giá" as DocGia
    state "Dùng tỷ giá gần nhất, giữ giờ gốc" as GiaCu
    state "Đọc trang phí" as DocPhi
    state "So với tỷ giá thị trường" as DoiChieu
    state "Lưu và công bố" as CongBo
    state "Lưu, chờ người duyệt" as ChoDuyet
    state "Bỏ qua lượt này" as BoQua
    state "Ngừng gọi Brastel" as Ngung

    [*] --> DuocGoi
    DuocGoi --> BoQua : Brastel đang giờ bảo trì
    DuocGoi --> Robots : được
    Robots --> BoQua : robots.txt không cho phép
    Robots --> TrangChu : chỉ Brastel
    Robots --> DocGia : các hãng khác
    TrangChu --> DocGia : giữ phiên xem trang
    TrangChu --> Ngung : bị trả 403
    DocGia --> DocPhi : đọc được
    DocGia --> GiaCu : DCOM lỗi trang
    DocGia --> Ngung : Brastel trả 403
    DocGia --> BoQua : hãng khác lỗi
    GiaCu --> DocPhi : có tỷ giá đã lưu
    GiaCu --> BoQua : chưa từng có
    DocPhi --> BoQua : không đọc được bảng phí
    DocPhi --> DoiChieu : đọc được
    DoiChieu --> CongBo : lệch tối đa 5%
    DoiChieu --> ChoDuyet : lệch hơn 5%
    CongBo --> [*]
    ChoDuyet --> [*]
    BoQua --> [*] : giờ sau thử lại
    Ngung --> [*] : tới khi khởi động lại dịch vụ
```

- Brastel trả 403 ở bất kỳ trang nào, kể cả trang phí, thì hệ thống coi là từ chối và ngừng gọi.
- Biểu phí chỉ tạo phiên bản mới khi phí thật sự đổi.
- Tỷ giá trùng thời điểm với bản đã có thì không lưu lại.
- E9pay và Cross đọc tỷ giá qua đúng dữ liệu mà trang công khai của họ hiển thị.

## 7. Vòng đời một tỷ giá của hãng

```mermaid
stateDiagram-v2
    state doichieu <<choice>>
    state "Chờ duyệt · QUARANTINED" as ChoDuyet
    state "Bị từ chối · REJECTED" as TuChoi
    state "Đang công bố · PUBLISHED" as CongBo {
        state "Mới" as Moi
        state "Có thể chưa cập nhật" as Cu
        state "Quá cũ, không đưa vào so sánh" as QuaCu
        [*] --> Moi
        Moi --> Cu : quá 6 giờ, nhập tay thì quá 72 giờ
        Cu --> QuaCu : quá 7 ngày
    }
    state "Lịch sử" as LichSu

    [*] --> doichieu : thu thập từ trang hoặc nhập tay
    [*] --> CongBo : Wise, không qua bước đối chiếu
    doichieu --> CongBo : lệch tối đa 5% so với thị trường
    doichieu --> ChoDuyet : lệch hơn 5%
    ChoDuyet --> CongBo : người khác duyệt
    ChoDuyet --> TuChoi : từ chối
    CongBo --> LichSu : có tỷ giá mới hơn
    TuChoi --> [*]
    LichSu --> [*]
```

- Người nhập tay không được tự duyệt tỷ giá của mình (BR-19).
- "Mới", "Có thể chưa cập nhật" và "Quá cũ" được tính lúc xem, theo thời điểm hãng công bố; CSDL chỉ lưu `PUBLISHED`.
- Trong lúc một tỷ giá chờ duyệt, trang so sánh vẫn dùng bản công bố gần nhất.

## 8. Hãng và giấy phép

Chỉ hãng có giấy phép đã kiểm chứng của đúng nước gửi mới xuất hiện trong kết quả so sánh (BR-02).

```mermaid
stateDiagram-v2
    state "Chờ kiểm chứng · PENDING (ẩn)" as Cho
    state "Đã kiểm chứng · VERIFIED (hiện)" as Duyet
    state "Đã thu hồi · REVOKED (ẩn)" as ThuHoi
    state "Hết hạn · EXPIRED (ẩn)" as HetHan
    state "Tắt hãng · INACTIVE (ẩn)" as Ngung

    [*] --> Cho : quản trị viên thêm
    [*] --> Duyet : hãng thu thập tự động
    Cho --> Duyet : khớp nguồn chính thức
    Duyet --> ThuHoi : bị thu hồi
    ThuHoi --> Duyet : kiểm chứng lại
    Duyet --> HetHan : quá hạn
    HetHan --> Duyet : gia hạn
    Duyet --> Ngung : tắt hãng
    Ngung --> Duyet : bật lại
```

`INACTIVE` là trạng thái của hãng, bốn trạng thái còn lại là của giấy phép. Giấy phép của các hãng thu thập tự động đã được kiểm tra trước khi đưa vào hệ thống. Khi quá ngày hết hạn, trang so sánh tự ẩn hãng dù trạng thái lưu trong CSDL chưa đổi. Quản trị viên chuyển được giữa mọi trạng thái giấy phép; sơ đồ chỉ vẽ các đường thường dùng.

## 9. Báo sai giá

Hai vòng đời liên quan nhau: từng báo cáo, và nhãn trên sản phẩm.

```mermaid
stateDiagram-v2
    state "Báo cáo của người dùng" as BaoCao {
        state "Đang mở · OPEN" as Mo
        state "Đã xử lý · RESOLVED" as XuLy
        state "Từ chối · REJECTED" as TuChoi
        [*] --> Mo : người dùng gửi
        Mo --> XuLy : quản trị viên sửa giá
        Mo --> TuChoi : báo cáo không đúng
        XuLy --> [*]
        TuChoi --> [*]
    }
    state "Nhãn trên sản phẩm" as SanPham {
        state "Bình thường" as BinhThuong
        state "Đang kiểm tra lại" as KiemTra
        [*] --> BinhThuong
        BinhThuong --> KiemTra : 3 báo cáo đang mở trong 1 giờ
        KiemTra --> BinhThuong : không còn báo cáo nào mở
    }
    [*] --> BaoCao
    [*] --> SanPham
```

Sản phẩm mang nhãn "Đang kiểm tra lại" vẫn nằm trong bảng xếp hạng. Quản trị viên cũng bật hoặc tắt nhãn này bằng tay được.

## 10. Ưu đãi

```mermaid
stateDiagram-v2
    state "Đang chạy · ACTIVE" as Chay
    state "Đang xác minh · UNDER_REVIEW" as XacMinh
    state "Đã ngừng · EXPIRED" as Ngung

    [*] --> Chay : quản trị viên nhập
    [*] --> Chay : đọc thấy trên trang của hãng
    Chay --> Chay : vẫn còn trên trang, gia hạn 3 ngày
    Chay --> XacMinh : 3 phản hồi "không dùng được" trong 24 giờ
    XacMinh --> Chay : quản trị viên xác nhận còn dùng được
    XacMinh --> Ngung : quản trị viên tắt, hoặc hãng gỡ
    Chay --> Ngung : quản trị viên tắt, hoặc hãng gỡ
    Ngung --> Chay : hãng đăng lại
```

- `ACTIVE`: hiện ở trang Ưu đãi, và được tính vào kết quả khi bật "Áp dụng ưu đãi người mới".
- `UNDER_REVIEW`: vẫn hiện ở trang Ưu đãi kèm nhãn, nhưng không tính vào kết quả.
- Quá ngày kết thúc thì ưu đãi tự ẩn, dù trạng thái lưu trong CSDL chưa đổi.
- "Hãng gỡ" và "hãng đăng lại" chỉ áp dụng cho ưu đãi tự động (hiện chỉ có Cross). Ưu đãi tự động bị quản trị viên tắt sẽ không tự bật lại khi trang của hãng vẫn đang ghi ưu đãi đó.

> **Từ `v0.6.0`, các sơ đồ 11 đến 15 mặc định tắt** (`ACCOUNTS_ENABLED=false`): web không còn đăng nhập thành viên, cảnh báo, nhắc gửi và link người nhận. Riêng quản trị viên vẫn đi theo sơ đồ 11, bắt đầu từ `/admin`; email không có quyền thì không được tạo mã.

## 11. Đăng nhập và phiên

```mermaid
stateDiagram-v2
    state "Khách" as Khach
    state "Nhập email" as Email
    state "Chờ nhập mã 6 số" as ChoMa
    state "Mã bị khóa" as Khoa
    state "Chờ Google xác nhận" as ChoGoogle
    state "Đã đăng nhập" as DaVao

    [*] --> Khach
    Khach --> Email : chọn email
    Email --> ChoMa : tạo mã, hạn 10 phút
    ChoMa --> DaVao : đúng mã
    ChoMa --> Khoa : sai 5 lần
    ChoMa --> Email : mã hết hạn
    Khoa --> Email : xin mã mới
    Khach --> ChoGoogle : chọn Google
    ChoGoogle --> DaVao : email đã xác minh
    ChoGoogle --> Khach : quá 10 phút hoặc bị từ chối
    DaVao --> Khach : đăng xuất, hoặc quá 30 ngày
    DaVao --> [*] : xóa tài khoản
```

- Mỗi email xin được tối đa 5 mã mỗi giờ. Nhập sai dưới 5 lần thì được nhập tiếp.
- Lần đăng nhập đầu tiên tự tạo tài khoản với vai trò `MEMBER`. Quản trị viên có thể nâng lên `DATA_OPS` (quản trị dữ liệu) hoặc `ADMIN`.
- Khách vẫn dùng được so sánh, biểu đồ, công cụ, ưu đãi và phiếu. Cảnh báo, nhắc gửi và link người nhận cần đăng nhập.
- Khi máy chủ chưa cấu hình SMTP, mã đăng nhập chỉ nằm trong log của máy chủ. Khi chưa có thông tin Google, nút Google không hiện.

## 12. Cảnh báo tỷ giá

Được xét mỗi giờ, ngay sau khi thu thập xong.

```mermaid
stateDiagram-v2
    state "Sẵn sàng báo · ACTIVE" as SanSang
    state "Chạm ngưỡng, xét điều kiện gửi" as Cham
    state "Đã báo, chờ rời ngưỡng · ACTIVE" as DaBao
    state "Hoàn thành · COMPLETED" as Xong
    state "Tạm dừng · PAUSED" as Dung

    [*] --> SanSang : tạo cảnh báo
    SanSang --> Cham : chạm ngưỡng
    Cham --> SanSang : chưa được gửi lúc này
    Cham --> DaBao : đã gửi, loại lặp lại
    Cham --> Xong : đã gửi, loại một lần
    DaBao --> SanSang : rời ngưỡng hơn 0,1%
    SanSang --> Dung : tạm dừng
    DaBao --> Dung : tạm dừng
    Dung --> SanSang : bật lại
    Xong --> SanSang : bật lại
```

- **Chưa được gửi lúc này:** đang trong giờ im lặng của người dùng, hoặc loại lặp lại đã báo trong 24 giờ qua. Lượt sau xét lại.
- **Tạm dừng** bằng nút trên trang, hoặc nhắn `TẮT` cho bot Telegram để dừng tất cả.
- Mỗi người có tối đa 10 cảnh báo đang bật, và xóa được cảnh báo ở mọi trạng thái.
- Vùng đệm 0,1% giúp không báo liên tục khi tỷ giá dao động quanh ngưỡng (BR-12).

> **Lỗi đã biết (`v0.6.0`):** loại "Tỷ giá ở mức cao trong 30 ngày" (`TREND_VERY_GOOD`) tạo được nhưng luôn đứng ở "Sẵn sàng báo", không bao giờ gửi. Hàm `condition` trong `notify.rs` chưa xử lý loại này. Bốn loại còn lại đi đúng sơ đồ.

## 13. Nhắc gửi tiền hằng tháng

```mermaid
stateDiagram-v2
    state "Đang bật · ACTIVE" as Bat {
        state "Chờ ngày lương" as ChoNgay
        state "Trong những ngày nhắc" as TrongKhung
        state "Đã nhắc hôm nay" as DaNhac
        state "Xong tháng này" as XongThang
        [*] --> ChoNgay
        ChoNgay --> TrongKhung : tới ngày lương
        TrongKhung --> DaNhac : tới giờ hẹn, có kênh phù hợp
        DaNhac --> TrongKhung : sang ngày mới
        TrongKhung --> ChoNgay : hết những ngày nhắc
        DaNhac --> ChoNgay : hết những ngày nhắc
        ChoNgay --> XongThang : bấm "Đã gửi tháng này"
        TrongKhung --> XongThang : bấm "Đã gửi tháng này"
        DaNhac --> XongThang : bấm "Đã gửi tháng này"
        XongThang --> ChoNgay : sang tháng mới
    }
    state "Tạm dừng · PAUSED" as Dung

    [*] --> Bat : tạo nhắc nhở
    Bat --> Dung : tạm dừng
    Dung --> Bat : bật lại
    Bat --> [*] : xóa
    Dung --> [*] : xóa
```

- Ngày lương rơi vào cuối tuần hoặc ngày lễ nước gửi thì lùi về ngày làm việc trước đó.
- Số ngày nhắc do người dùng đặt, từ 0 đến 7 ngày sau ngày lương (mặc định 3). Mỗi ngày nhắc tối đa một lần.

## 14. Gửi thông báo

Cảnh báo, nhắc gửi và xác nhận "đã nhận tiền" đều đi qua cùng một hàng đợi.

```mermaid
stateDiagram-v2
    state "Trong hàng đợi · PENDING" as Cho
    state "Đang gửi" as Gui
    state "Chờ thử lại · PENDING" as ThuLai
    state "Đã gửi · SENT" as Xong
    state "Thất bại · FAILED" as Hong

    [*] --> Cho : người dùng có kênh Email hoặc Telegram
    Cho --> Gui : lượt quét 10 giây, tối đa 20 tin
    Gui --> Xong : thành công
    Gui --> ThuLai : lỗi lần 1 đến 4
    ThuLai --> Gui : sau 2, 4, 8, 16 phút
    Gui --> Hong : lỗi lần thứ 5
    Xong --> [*]
    Hong --> [*]
```

Kết nối Telegram đi theo vòng riêng:

```mermaid
stateDiagram-v2
    state "Chưa kết nối" as Chua
    state "Chờ mở bot" as Cho
    state "Đã kết nối · CONNECTED" as Co

    [*] --> Chua
    Chua --> Cho : bấm "Kết nối Telegram"
    Cho --> Co : mở bot bằng link vừa tạo
    Cho --> Chua : link quá 15 phút
    Co --> Chua : ngắt kết nối
```

Khi chưa cấu hình SMTP hoặc token bot, tin của kênh đó sẽ đi hết 5 lần thử rồi thành `FAILED`.

## 15. Link theo dõi cho người nhận

```mermaid
stateDiagram-v2
    state "Đang hiệu lực" as HieuLuc {
        state "Đã gửi, đang xử lý" as DangXuLy
        state "Tới giờ dự kiến về" as DuKien
        state "Đã xác nhận nhận tiền" as DaNhan
        [*] --> DangXuLy
        DangXuLy --> DuKien : qua giờ dự kiến
        DangXuLy --> DaNhan : bấm "Đã nhận được tiền"
        DuKien --> DaNhan : bấm "Đã nhận được tiền"
    }
    state "Đã thu hồi" as ThuHoi
    state "Đã hết hạn" as HetHan

    [*] --> HieuLuc : người gửi tạo link, hạn 1 đến 30 ngày
    HieuLuc --> ThuHoi : người gửi thu hồi
    HieuLuc --> HetHan : quá hạn
    ThuHoi --> [*] : mở link báo 410
    HetHan --> [*] : mở link báo 410
```

"Tới giờ dự kiến về" chỉ là ước tính theo lịch của hãng. Wischeck không biết trạng thái thật của giao dịch; chỉ người nhận xác nhận mới là đã nhận. Khi có xác nhận, người gửi được báo qua hàng đợi ở mục 14.

## 16. Phát hành phiên bản mới

```mermaid
stateDiagram-v2
    state "Code trên nhánh main" as Main
    state "CI kiểm tra" as CI {
        state "Định dạng" as Fmt
        state "Clippy" as Clippy
        state "Test với PostgreSQL" as Test
        state "Quy chuẩn giao diện" as QuyChuan
        [*] --> Fmt
        Fmt --> Clippy
        Clippy --> Test
        Test --> QuyChuan
        QuyChuan --> [*]
    }
    state "Sửa lỗi" as Sua
    state "Gắn tag phiên bản" as Tag
    state "Build và đóng gói" as Build
    state "Chép lên máy chủ, so sha256" as Chep
    state "Cài và khởi động lại" as Cai
    state "Kiểm tra /healthz trong 30 giây" as Health
    state "Đang chạy bản mới" as Moi
    state "Quay lại bản trước" as QuayLai

    [*] --> Main : đẩy code
    Main --> CI
    CI --> Sua : có bước không đạt
    Sua --> Main
    CI --> Tag : đạt
    Tag --> Build
    Build --> Sua : lỗi
    Build --> Chep : có gói trên GitHub Release
    Chep --> Cai : khớp sha256
    Cai --> Health
    Health --> Moi : trả "ok"
    Health --> QuayLai : không phản hồi
    QuayLai --> Sua
    Moi --> [*]
```

Chỉ sửa tài liệu thì dừng ở bước CI, không cần gắn tag. Máy chủ giữ 3 bản gần nhất để quay lui.
