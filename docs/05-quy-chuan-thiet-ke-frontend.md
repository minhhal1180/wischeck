# WISCHECK — QUY CHUẨN THIẾT KẾ FRONTEND

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản | 1.0 |
| Phạm vi | Toàn bộ giao diện web app (trang người dùng, trang người nhận, trang quản trị, ảnh phiếu so sánh) |
| Phong cách | **Nền trắng · xanh dương kiểu Facebook · công nghệ, vuông vức** |
| Công nghệ áp dụng | Askama (template) + htmx + Tailwind CSS (CLI standalone) + uPlot |
| File đi kèm | [design/tokens.css](design/tokens.css) (design token) · [design/preview.html](design/preview.html) (trang xem trước component) |
| Tài liệu liên quan | [01-ke-hoach-phat-trien.md](01-ke-hoach-phat-trien.md) · [02-URD.md](02-URD.md) §6 (yêu cầu trải nghiệm) · [03-SRS.md](03-SRS.md) §7.1 |

> **Ghi chú thương hiệu:** bảng màu *lấy cảm hứng* từ xanh dương của Facebook. Wischeck **không** dùng logo, tên, biểu tượng hay hình ảnh của Facebook/Meta.

---

## 1. Nguyên tắc thiết kế

| # | Nguyên tắc | Áp dụng cụ thể |
|---|---|---|
| 1 | **Con số là nhân vật chính** | Số VND thực nhận luôn là chữ to nhất và đậm nhất trong một kết quả; phí ẩn hiển thị bằng màu đỏ có số tiền cụ thể |
| 2 | **Vuông vức = chính xác** | Button, ô nhập, tag, bảng, thông báo đều có góc vuông 0px. Cảm giác "công cụ kỹ thuật", nghiêm túc như bảng tính tài chính |
| 3 | **Trắng và thoáng** | Nền trắng tuyệt đối; phân vùng bằng đường kẻ 1px và nền xám rất nhạt, hạn chế đổ bóng |
| 4 | **Một màu hành động** | Chỉ xanh dương dùng cho hành động và trạng thái đang chọn. Đỏ, xanh lá, vàng chỉ mang nghĩa (lỗi/phí ẩn, tốt, cảnh báo) |
| 5 | **Mobile-first, máy yếu, mạng yếu** | Thiết kế ở 360px trước; JS tối thiểu; không ảnh trang trí nặng |
| 6 | **Dễ hiểu với người không rành tài chính** | Câu chữ ngắn, xưng "bạn", có ⓘ giải thích thuật ngữ |

---

## 2. Màu sắc

### 2.1 Bảng màu gốc (primitive)

**Xanh dương (brand)**

| Token | Hex | Dùng cho |
|---|---|---|
| `blue-50` | `#E7F0FE` | Nền trạng thái được chọn, nền kết quả tốt nhất |
| `blue-100` | `#D0E2FD` | Nền hover của nút phụ |
| `blue-200` | `#A6C8FA` | Viền nhạt, vùng biểu đồ |
| `blue-300` | `#74A9F7` | Nét phụ biểu đồ |
| `blue-400` | `#4A90F5` | — |
| **`blue-500`** | **`#1877F2`** | **Màu thương hiệu**: logo chữ, icon, vòng focus, nét chính biểu đồ, chữ ≥ 24px |
| **`blue-600`** | **`#166FE5`** | **Màu hành động**: nền nút chính, link, tab đang chọn |
| `blue-700` | `#1360CC` | Hover của nút chính; chữ đặt trên nền `blue-50` |
| `blue-800` | `#0F55B8` | Nút chính khi đang nhấn |
| `blue-900` | `#0B3F8A` | Chữ tiêu đề nhấn mạnh (hiếm dùng) |

**Xám trung tính**

| Token | Hex | Dùng cho |
|---|---|---|
| `white` | `#FFFFFF` | Nền trang, nền thẻ, nền ô nhập |
| `gray-50` | `#F7F8FA` | Nền vùng phụ (thanh bộ lọc, chân trang, header bảng) |
| `gray-100` | `#F0F2F5` | Nền nút phụ trung tính, skeleton loading |
| `gray-200` | `#E4E6EB` | Đường kẻ phân cách, viền thẻ |
| `gray-300` | `#CED0D4` | Viền nút phụ trung tính, viền khi disabled |
| `gray-500` | `#8A8D91` | **Viền ô nhập**, placeholder, chữ disabled |
| `gray-600` | `#65676B` | Chữ phụ (nhãn, chú thích, thời gian cập nhật) |
| `gray-700` | `#444950` | Icon trung tính |
| `gray-900` | `#1C1E21` | Chữ chính |

**Ngữ nghĩa**

| Nhóm | Đậm (chữ/icon) | Chữ trên nền nhạt | Nền nhạt | Dùng cho |
|---|---|---|---|---|
| Thành công | `#1A7F37` | `#1A7F37` | `#E6F4EA` | "Có giấy phép", "Tốt hơn thị trường", nhãn xu hướng tốt |
| Nguy hiểm | `#E41E3F` | `#B71A35` | `#FDECEF` | **Phí ẩn**, lỗi nhập liệu, xóa |
| Cảnh báo | `#9A6700` (chữ), `#F7B928` (icon/viền) | `#9A6700` | `#FEF6E0` | "Có thể chưa cập nhật", cuối tuần chậm, chế độ demo |
| Thông tin | `#166FE5` | `#1360CC` | `#E7F0FE` | Gợi ý, ghi chú |

### 2.2 Token ngữ nghĩa (dùng trong code)

Code chỉ dùng **token ngữ nghĩa**, không dùng hex hay token gốc trực tiếp.

| Token CSS | Giá trị | Ý nghĩa |
|---|---|---|
| `--c-bg` | `white` | Nền trang |
| `--c-bg-subtle` | `gray-50` | Nền vùng phụ |
| `--c-bg-muted` | `gray-100` | Nền nút trung tính, skeleton |
| `--c-text` | `gray-900` | Chữ chính |
| `--c-text-2` | `gray-600` | Chữ phụ |
| `--c-text-disabled` | `gray-500` | Chữ disabled, placeholder |
| `--c-border` | `gray-200` | Viền thẻ, đường kẻ |
| `--c-border-strong` | `gray-500` | Viền ô nhập, checkbox |
| `--c-brand` | `blue-500` | Thương hiệu, focus |
| `--c-action` / `-hover` / `-active` | `blue-600` / `blue-700` / `blue-800` | Nút chính, link |
| `--c-action-subtle` | `blue-50` | Nền "được chọn" |
| `--c-on-action-subtle` | `blue-700` | Chữ trên nền "được chọn" |
| `--c-success`, `--c-success-bg` | `#1A7F37`, `#E6F4EA` | |
| `--c-danger`, `--c-danger-strong`, `--c-danger-bg` | `#E41E3F`, `#B71A35`, `#FDECEF` | |
| `--c-warning`, `--c-warning-icon`, `--c-warning-bg` | `#9A6700`, `#F7B928`, `#FEF6E0` | |

### 2.3 Độ tương phản (đã tính theo WCAG 2.1)

| Cặp màu | Tỷ lệ | Kết luận |
|---|---|---|
| `#1C1E21` trên trắng | 16,7 : 1 | ✅ Mọi cỡ chữ |
| `#65676B` trên trắng | 5,7 : 1 | ✅ Chữ phụ |
| `#166FE5` trên trắng (link) | 4,7 : 1 | ✅ AA |
| Trắng trên `#166FE5` (nút chính) | 4,7 : 1 | ✅ AA |
| Trắng trên `#1360CC` (hover) | 5,8 : 1 | ✅ AA |
| Trắng trên `#1877F2` | 4,2 : 1 | ⚠️ Chỉ cho chữ ≥ 24px hoặc ≥ 19px đậm, icon, viền. **Không dùng làm nền nút có chữ thường** |
| `#1360CC` trên `#E7F0FE` | 5,1 : 1 | ✅ Chữ trên nền "được chọn" |
| `#166FE5` trên `#E7F0FE` | 4,1 : 1 | ❌ Không dùng cho chữ nhỏ |
| `#E41E3F` trên trắng (phí ẩn) | 4,6 : 1 | ✅ AA |
| `#B71A35` trên `#FDECEF` | 5,7 : 1 | ✅ |
| `#1A7F37` trên trắng / trên `#E6F4EA` | 5,1 / 4,6 : 1 | ✅ |
| `#9A6700` trên trắng / trên `#FEF6E0` | 4,8 / 4,5 : 1 | ✅ |
| `#8A8D91` (viền ô nhập) trên trắng | 3,3 : 1 | ✅ Đạt 3:1 cho viền thành phần giao diện; ❌ không dùng cho chữ cần đọc |

> **Chế độ tối (dark mode):** ngoài phạm vi đồ án (HPT). Trang luôn đặt `color-scheme: light`.

---

## 3. Kiểu chữ

### 3.1 Font
- **Chính:** **Be Vietnam Pro** (Google Fonts, giấy phép OFL, hỗ trợ đầy đủ dấu tiếng Việt). **Tự host** file `woff2` trong `static/fonts/` (chỉ các weight 400, 500, 600, 700, subset `latin` + `vietnamese`), `font-display: swap`.
- **Fallback:** `system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif`.
- **Mono** (mã tham chiếu, ID, mã ưu đãi): `"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`. Chỉ dùng cho dữ liệu kỹ thuật, không dùng làm nhãn trang trí.
- **Số:** mọi con số tiền, tỷ giá, phần trăm dùng `font-variant-numeric: tabular-nums` để các cột thẳng hàng.

### 3.2 Thang chữ (mobile → desktop)

| Token | Cỡ / dòng | Weight | Dùng cho |
|---|---|---|---|
| `display` | 32/40 → 40/48 | 700 | Số tiền thực nhận ở vị trí nổi bật (kết quả #1, phiếu so sánh) |
| `h1` | 24/32 → 32/40 | 700 | Tiêu đề trang |
| `h2` | 20/28 → 24/32 | 600 | Tiêu đề khu vực |
| `h3` | 18/26 | 600 | Tiêu đề thẻ, tên nhà cung cấp |
| `body-lg` | 17/26 | 400 | Đoạn giới thiệu |
| `body` | 16/24 | 400 | Nội dung mặc định, ô nhập (≥ 16px để iOS không tự phóng to) |
| `label` | 14/20 | 600 | Nhãn form, tiêu đề cột bảng (viết hoa chữ đầu câu, **không** viết hoa toàn bộ) |
| `small` | 14/20 | 400 | Chú thích, thời gian cập nhật |
| `caption` | 13/18 | 400 | Ghi chú nhỏ nhất (miễn trừ trách nhiệm). **Không nhỏ hơn 13px** |

- Tiêu đề dùng `letter-spacing: -0.01em`; nội dung để mặc định.
- Độ dài dòng tối đa khoảng 70 ký tự (`max-width: 68ch`) cho đoạn văn.

---

## 4. Khoảng cách, lưới, kích thước

### 4.1 Thang khoảng cách (bội số 4px)
`0 · 4 · 8 · 12 · 16 · 20 · 24 · 32 · 40 · 48 · 64` (token `--s-0` … `--s-64`).

| Ngữ cảnh | Giá trị |
|---|---|
| Padding trong thẻ | 16px (mobile) / 20px (≥ 768px) |
| Khoảng cách giữa các thẻ kết quả | 12px |
| Khoảng cách giữa các khu vực | 32px (mobile) / 48px (desktop) |
| Lề trang hai bên | 16px (mobile) / 24px (tablet) / tự động căn giữa (desktop) |

### 4.2 Lưới & breakpoint

| Tên | Từ | Cột | Container |
|---|---|---|---|
| (mặc định) | 0 | 4 | 100% − 32px |
| `sm` | 640px | 4 | 100% − 32px |
| `md` | 768px | 8 | 100% − 48px |
| `lg` | 1024px | 12 | 960px |
| `xl` | 1280px | 12 | 1120px |

Trang so sánh trên desktop: cột trái 4/12 (form + bộ lọc, dính khi cuộn), cột phải 8/12 (kết quả).

### 4.3 Kích thước chạm
- Vùng chạm tối thiểu **44 × 44px** cho mọi thành phần bấm được trên mobile.
- Chiều cao control: `sm` 32px (chỉ trang quản trị và desktop) · `md` 40px · `lg` 48px (nút chính trên mobile).

---

## 5. Bo góc — quy định bắt buộc

Wischeck dùng **góc vuông** làm ngôn ngữ hình khối chính.

| Token | Giá trị | Áp dụng cho |
|---|---|---|
| `--r-0` (mặc định) | **0px** | **Button** (mọi biến thể), **ô nhập**, select, textarea, **checkbox**, **tag/chip lọc**, **badge**, tab, segmented control, **bảng**, alert/banner, toast, tooltip, dropdown menu, phân trang, thanh tiến trình, skeleton, **thẻ kết quả so sánh**, switch (cả track và thumb) |
| `--r-container` | **4px** | Chỉ các khối nổi lớn: **modal**, bottom sheet (2 góc trên), khung **ảnh phiếu so sánh** PNG |
| `--r-full` | 9999px | Chỉ những thứ **về bản chất là hình tròn**: radio, avatar, chấm trạng thái, spinner |

**Quy tắc:**
1. Không thành phần nào ngoài danh sách `--r-container` và `--r-full` được bo góc.
2. Vòng focus cũng vuông (dùng `outline`, không dùng `box-shadow` bo tròn).
3. Trong Tailwind, chỉ dùng `rounded-none` (mặc định), `rounded-container`, `rounded-full`. Các lớp `rounded-sm|md|lg|xl|2xl|3xl` bị cấm (CI có bước kiểm tra, xem §11.3).

---

## 6. Viền, đổ bóng, nhấn kiểu công nghệ

### 6.1 Viền
- Viền tiêu chuẩn: `1px solid var(--c-border)` (`#E4E6EB`) cho thẻ, bảng, đường kẻ.
- Viền control: `1px solid var(--c-border-strong)` (`#8A8D91`).
- Trạng thái được chọn: `1px solid var(--c-action)` + nền `--c-action-subtle`.

### 6.2 Đổ bóng (chỉ cho lớp nổi)
| Token | Giá trị | Dùng cho |
|---|---|---|
| `--sh-0` | không | Mặc định của thẻ, nút, ô nhập (**phẳng**) |
| `--sh-1` | `0 1px 2px rgba(0,0,0,.08)` | Header dính khi cuộn |
| `--sh-2` | `0 4px 12px rgba(0,0,0,.12)` | Dropdown, tooltip, toast |
| `--sh-3` | `0 12px 28px rgba(0,0,0,.16), 0 2px 4px rgba(0,0,0,.08)` | Modal, bottom sheet |

### 6.3 Dấu hiệu "công nghệ" được phép
- **Lưới chấm** rất nhạt (`gray-200`, bước 16px) làm nền cho dải hero của trang chủ.
- **Đường kẻ mảnh 1px** chia cột số liệu; số căn phải, `tabular-nums`.
- **Mono** cho ID lượt so sánh, mã ưu đãi, thời điểm cập nhật dạng kỹ thuật.
- **Thanh tỷ lệ phẳng** (không bo góc) để so sánh chi phí giữa các kênh.

**Không dùng:** gradient tím/neon, glassmorphism, bóng đổ dày, viền bo tròn lớn, emoji làm icon, chữ in hoa giãn chữ làm nhãn trang trí.

---

## 7. Icon & hình ảnh

- Bộ icon: **Lucide** (giấy phép ISC), nhúng dạng SVG sprite tự host; nét 1.75px; kích thước 16px (trong chữ nhỏ), **20px** (mặc định), 24px (điều hướng).
- Màu icon kế thừa `currentColor`; icon trang trí đặt `aria-hidden="true"`, icon đứng một mình phải có `aria-label`.
- Bộ icon dùng chung:

| Ý nghĩa | Icon Lucide |
|---|---|
| Có giấy phép | `shield-check` |
| Phí ẩn | `eye-off` |
| Tốc độ/ETA | `clock` |
| Cảnh báo tỷ giá | `bell` |
| Tốt nhất | `trophy` hoặc `badge-check` |
| Thông tin ⓘ | `info` |
| Cảnh báo | `triangle-alert` |
| Nộp tiền mặt | `store` |
| Ngân hàng | `landmark` |
| Ví điện tử | `wallet` |
| Chia sẻ | `share-2` |
| Mở trang nhà cung cấp | `arrow-up-right` |

- Logo nhà cung cấp: dùng **biểu tượng chính thức** do chính hãng công bố trên trang web (apple-touch-icon, favicon hoặc phần biểu tượng cắt từ logo chính thức), lưu trong `static/img/providers/<slug>.png` (96×96, nền trong suốt), không tải trực tiếp từ trang của hãng. Hiển thị trong khung vuông 40×40 (thẻ) hoặc 32×32 (bảng), nền trắng, viền `--c-border`, `object-fit: contain`, đệm 2px. Không tự vẽ lại, đổi màu hay bóp méo logo. Chưa có logo thì dùng ô chữ cái đầu. **Khung không bo tròn** (logo gốc của hãng có bo góc thì giữ nguyên).
- Logo Wischeck: biểu tượng "WiC" (nền xanh gradient, góc bo sẵn trong ảnh) 32×32px đặt trước chữ "wischeck" viết thường, Be Vietnam Pro 700, màu `--c-brand`. File: `static/img/logo-{64,192,512}.png`, `favicon.ico`, `apple-touch-icon.png`.

---

## 8. Chuyển động

| Token | Giá trị | Dùng cho |
|---|---|---|
| `--dur-fast` | 120ms | Hover, đổi màu nút |
| `--dur-base` | 200ms | Mở rộng chi tiết phí, dropdown, toast |
| `--ease` | `cubic-bezier(0.2, 0, 0, 1)` | Mọi chuyển động |

- Chỉ chuyển động `opacity`, `transform`, `background-color`, `border-color`.
- Khi htmx đang tải (`.htmx-request`), danh sách kết quả mờ xuống `opacity: .5`, kèm thanh tiến trình 2px chạy ngang ở mép trên danh sách.
- `@media (prefers-reduced-motion: reduce)`: tắt mọi chuyển động.

---

## 9. Thành phần (component)

> Quy ước tên class: `wc-<component>` và `wc-<component>--<biến thể>`. Mỗi component là một **macro Askama** trong `templates/components/` để mọi trang dùng chung.

### 9.1 Button

| Biến thể | Nền | Chữ | Viền | Hover | Dùng cho |
|---|---|---|---|---|---|
| `primary` | `--c-action` | trắng | không | `--c-action-hover` | Hành động chính duy nhất của màn hình ("So sánh", "Gửi với App B", "Tạo cảnh báo") |
| `secondary` | trắng | `--c-action` | 1px `--c-action` | nền `blue-50`, chữ `blue-700` | Hành động phụ ("Tạo phiếu gửi người nhà", "Chi tiết") |
| `neutral` | `--c-bg-muted` | `--c-text` | 1px `gray-300` | nền `gray-200` | Hủy, đóng, hành động trung tính |
| `ghost` | trong suốt | `--c-action` | không | nền `blue-50` | Hành động nhỏ trong thẻ, thanh công cụ |
| `danger` | `--c-danger` | trắng | không | `--c-danger-strong` | Xóa cảnh báo, xóa tài khoản |
| `link` | trong suốt | `--c-action` | không | gạch chân | Liên kết dạng nút trong đoạn văn |

| Kích thước | Cao | Padding ngang | Chữ | Icon |
|---|---|---|---|---|
| `sm` | 32px | 12px | 14px/600 | 16px |
| `md` (mặc định) | 40px | 16px | 15px/600 | 20px |
| `lg` | 48px | 20px | 16px/600 | 20px |

**Quy định:**
- **Góc vuông 0px.** Không đổ bóng.
- Khoảng cách icon–chữ 8px; icon đặt trước chữ, trừ icon `arrow-up-right` (đặt sau).
- Nút chính trên mobile: kích thước `lg`, `width: 100%`.
- Mỗi màn hình **tối đa 1** nút `primary` trong cùng một vùng nhìn.
- Trạng thái:
  - `:focus-visible` → `outline: 2px solid var(--c-brand); outline-offset: 2px`.
  - `:active` → nền `blue-800`.
  - `disabled` → nền `gray-100`, chữ `gray-500`, viền `gray-300`, `cursor: not-allowed`.
  - `loading` → giữ nguyên độ rộng, thay icon bằng spinner 16px, `aria-busy="true"`.
- Nhãn là động từ + đối tượng, viết hoa chữ đầu: "Tạo cảnh báo", không viết "TẠO CẢNH BÁO" hay "OK".

```html
{# templates/components/button.html #}
{% macro button(label, variant="primary", size="md", icon="", type="button", attrs="") %}
<button type="{{ type }}" class="wc-btn wc-btn--{{ variant }} wc-btn--{{ size }}" {{ attrs|safe }}>
  {% if icon != "" %}<svg class="wc-icon" aria-hidden="true"><use href="/static/icons.svg#{{ icon }}"/></svg>{% endif %}
  <span>{{ label }}</span>
</button>
{% endmacro %}
```

### 9.2 Ô nhập (Input, Select, Textarea)
- Cao 48px (mobile) / 40px (desktop); padding ngang 12px; chữ 16px; **góc vuông**.
- Viền `1px solid --c-border-strong`; nền trắng.
- Focus: viền `--c-brand` + `box-shadow: inset 0 0 0 1px var(--c-brand)` (viền dày 2px, vẫn vuông, không làm nhảy layout).
- Lỗi: viền `--c-danger`, kèm dòng thông báo bên dưới (14px, màu `--c-danger`, có icon `triangle-alert`), `aria-invalid="true"` và `aria-describedby`.
- Disabled: nền `gray-50`, chữ `gray-500`.
- **Nhãn luôn nằm trên ô** (14px/600), không dùng placeholder thay nhãn. Placeholder chỉ là ví dụ ("Ví dụ: 100.000").
- **Ô nhập số tiền** (thành phần quan trọng nhất):
  - `inputmode="decimal"`, tự định dạng dấu chấm phân cách hàng nghìn khi gõ ("100.000").
  - Hậu tố loại tiền đặt trong ô, bên phải: khối vuông nền `gray-50`, viền trái `gray-200`, chữ 16px/600 ("JPY ▾").
  - Cỡ chữ giá trị 20px/600 (`tabular-nums`) để nổi bật.
  - Nút gợi ý nhanh dạng chip bên dưới: `50.000` · `100.000` · `200.000`.

### 9.3 Checkbox, Radio, Switch
| Thành phần | Kích thước | Hình | Trạng thái chọn |
|---|---|---|---|
| Checkbox | 18×18px (vùng chạm 44px) | **Vuông 0px**, viền `gray-500` | Nền `--c-action`, dấu ✓ trắng |
| Radio | 18×18px | **Tròn** (`--r-full`) | Viền `--c-action` 2px + chấm 8px |
| Switch | track 36×20, thumb 16×16 | **Vuông cả track và thumb** | Track `--c-action`, thumb trắng trượt sang phải |

### 9.4 Chip lọc (Filter chip)
- Cao 36px (vùng chạm vẫn đạt 44px nhờ khoảng cách), padding 12px, chữ 14px/500, **góc vuông**.
- Mặc định: nền trắng, viền `gray-300`, chữ `--c-text`.
- Đang chọn: nền `blue-50`, viền `--c-action`, chữ `blue-700`, icon ✓ 16px ở đầu.
- Nhóm chip xuống dòng tự nhiên (`flex-wrap`), khoảng cách 8px; có nút "Xóa lọc" (`ghost`, `sm`) cuối nhóm.
- Dùng `<button aria-pressed="true|false">` hoặc checkbox ẩn có `<label>`.

### 9.5 Badge (nhãn trạng thái)
Cao 24px, padding 8px, chữ 13px/600, **góc vuông**, có icon 14px.

| Badge | Kiểu | Ví dụ |
|---|---|---|
| Nhận nhiều nhất | Nền `--c-action`, chữ trắng | icon `trophy` + "Nhận nhiều nhất" (chế độ "Nhà tôi nhận": "Trả ít nhất") |
| Có giấy phép | Nền `--c-success-bg`, chữ `--c-success` | icon `shield-check` + "Có giấy phép" |
| Tức thì / Trong ngày / 1–3 ngày | Nền `gray-100`, chữ `--c-text` | icon `clock` + "Tức thì" |
| Có thể chưa cập nhật | Nền `--c-warning-bg`, chữ `--c-warning` | icon `triangle-alert` |
| Ưu đãi người mới | Viền `--c-action`, chữ `blue-700`, nền trắng | |
| Tài trợ | Nền `gray-100`, chữ `gray-600` | Luôn tách riêng, không nằm trong bảng xếp hạng |

### 9.6 Segmented control (chọn chế độ "Tôi gửi" / "Nhà tôi nhận")
- Hai ô liền nhau, cao 40px, **góc vuông**, viền ngoài 1px `gray-300`.
- Ô đang chọn: nền `--c-action`, chữ trắng 600. Ô còn lại: nền trắng, chữ `--c-text-2`.
- `role="radiogroup"`; dùng phím mũi tên để chuyển.

### 9.7 Tab
- Chữ 15px/600; tab đang chọn có chữ `--c-action` và **gạch chân 2px vuông** `--c-action`; tab khác chữ `--c-text-2`.
- Đường kẻ dưới toàn hàng 1px `--c-border`. Trên mobile, hàng tab cuộn ngang.

### 9.8 Thẻ kết quả so sánh (Result card) — thành phần cốt lõi

```
┌──────────────────────────────────────────────────────────┐
│ [Nhận nhiều nhất] [Có giấy phép]                 #1      │
│ ┌──┐ App B                                               │
│ └──┘ Chuyển khoản → Tài khoản ngân hàng VN               │
│                                                          │
│ Người nhà nhận                                           │
│ 16.962.126 đ                         (display, 700)      │
│                                                          │
│ Phí 980 ¥ (~168.560 đ) · Phí ẩn tỷ giá ~69.314 đ (0,41%) │
│ Tỷ giá 171,30 · Thị trường 172,00                        │
│ ⏱ Tức thì · về trước 12:40 hôm nay                       │
│ ──────────────────────────────────────────────────────── │
│ [ Chi tiết ]                     [ Gửi với App B ↗ ]     │
└──────────────────────────────────────────────────────────┘
```

| Phần tử | Quy định |
|---|---|
| Khung | Nền trắng, viền 1px `--c-border`, **góc vuông**, padding 16/20px |
| Kết quả #1 | Nền `blue-50`, viền 1px `--c-action` (không dùng thanh màu bên cạnh) |
| Thứ hạng | Góc phải trên, mono 14px `--c-text-2` ("#1") |
| Số thực nhận | `display` (#1) hoặc 28px/700 (các hạng khác), `tabular-nums`, màu `--c-text` |
| Chênh lệch với #1 | Ngay dưới số thực nhận, 14px `--c-danger`: "Ít hơn 20.126 đ so với kênh tốt nhất" |
| Phí ẩn | Màu `--c-danger`, có icon `eye-off` và ⓘ giải thích; nếu tỷ giá tốt hơn thị trường thì hiển thị "Tốt hơn thị trường 0,2%" màu `--c-success` |
| Thanh chi phí | Thanh ngang phẳng 6px chia 2 đoạn: phí niêm yết (`gray-500`) + phí ẩn (`--c-danger`), độ dài tỷ lệ với tổng chi phí của kênh tệ nhất |
| Hành động | `secondary` "Chi tiết" (mở rộng tại chỗ bằng htmx) + `primary` "Gửi với …" (icon `arrow-up-right`). Trên mobile cả hai nút rộng 50% |
| Không đủ điều kiện | Toàn thẻ `opacity: .6`, lý do màu `--c-warning`, không có nút "Gửi với …" |

### 9.9 Bảng (desktop, trang quản trị)
- **Không bo góc**, viền ngoài 1px `--c-border`; header nền `gray-50`, chữ 14px/600 `--c-text-2`.
- Hàng cao 48px (người dùng) / 40px (quản trị); kẻ ngang 1px; hover hàng nền `gray-50`.
- Cột số căn phải, `tabular-nums`; cột hành động căn phải.
- Trên mobile (< 600px): bảng chuyển thành danh sách xếp chồng (mỗi ô có nhãn) hoặc đặt trong vùng cuộn ngang.

### 9.10 Alert / Banner
- Toàn chiều rộng khung chứa, **góc vuông**, padding 12/16px, icon 20px bên trái, viền 1px cùng tông màu.

| Loại | Nền | Viền | Chữ/icon |
|---|---|---|---|
| Thông tin | `blue-50` | `blue-200` | `blue-700` |
| Thành công | `#E6F4EA` | `#A7D7B5` | `#1A7F37` |
| Cảnh báo | `#FEF6E0` | `#F7B928` | `#9A6700` |
| Lỗi | `#FDECEF` | `#F5A3B1` | `#B71A35` |

Banner cố định: *"Dự án học thuật — số liệu mang tính tham khảo"* ở chân trang (caption, `gray-600`); banner vàng *"Đang ở chế độ demo"* khi `DEMO_MODE=true`.

### 9.11 Toast
Góc dưới (mobile: đáy màn hình, rộng 100% − 32px; desktop: góc phải dưới, rộng 360px), nền `gray-900`, chữ trắng, **góc vuông**, `--sh-2`, tự ẩn sau 4 giây, có nút đóng; `role="status"`.

### 9.12 Modal & Bottom sheet
- Desktop: modal rộng tối đa 520px, `--r-container` (4px), `--sh-3`, lớp phủ `rgba(28,30,33,.5)`.
- Mobile: bottom sheet trượt từ đáy, bo 4px ở 2 góc trên, có thanh kéo 32×4px **vuông** màu `gray-300`.
- Tiêu đề h3, nút đóng `ghost` icon `x` (44px), nút hành động ở đáy (primary bên phải).
- Bẫy focus (focus trap) khi mở; `Esc` để đóng; trả focus về nút đã mở.

### 9.13 Tooltip / Giải thích ⓘ
- Bấm (không chỉ hover) vào icon `info` để mở popover rộng tối đa 280px, **góc vuông**, nền trắng, viền `--c-border`, `--sh-2`, chữ 14px.
- Nội dung mẫu cho "Phí ẩn": *"Chênh lệch giữa tỷ giá app áp dụng và tỷ giá thị trường. Bạn không thấy khoản này trên app, nhưng người nhà nhận ít tiền hơn."*

### 9.14 Skeleton, trạng thái rỗng, lỗi
- Skeleton: khối **vuông** nền `gray-100`, hiệu ứng nhấp nháy opacity (tắt khi reduced motion), cùng kích thước với nội dung thật.
- Trạng thái rỗng: icon 40px `gray-500`, tiêu đề h3, một câu hướng dẫn, một nút hành động (ví dụ: "Không có kênh phù hợp với bộ lọc" → nút "Bỏ bớt bộ lọc").
- Lỗi tải: alert lỗi + nút "Thử lại" (`secondary`).

### 9.15 Biểu đồ tỷ giá (uPlot)
| Thành phần | Quy định |
|---|---|
| Đường tỷ giá thị trường | 2px, `--c-brand` (`#1877F2`), vùng dưới đường tô `rgba(24,119,242,.08)` |
| Đường trung bình kỳ | 1px nét đứt `gray-500`, nhãn "TB 30 ngày" |
| Ngưỡng cảnh báo của người dùng | 1px nét đứt `--c-warning-icon` |
| Điểm cao/thấp nhất | Chấm vuông 6px, nhãn giá trị 13px |
| Lưới | Ngang 1px `gray-200`; không có lưới dọc |
| Trục | Chữ 13px `gray-600`, số định dạng kiểu Việt Nam |
| Tooltip | Theo §9.13, hiển thị ngày + tỷ giá |
| Chọn khung thời gian | Segmented control `7 ngày · 30 ngày · 90 ngày` ở góc trên phải |

### 9.16 Header, điều hướng, chân trang
- **Header:** nền trắng, cao 56px, viền dưới 1px `--c-border`; khi cuộn thì dính và thêm `--sh-1`. Trái: logo; phải (desktop): "So sánh · Biểu đồ · Công cụ · Cảnh báo" + nút `secondary sm` "Đăng nhập". Mobile: icon menu 44px mở bottom sheet điều hướng.
- **Mục đang chọn:** chữ `--c-action` + gạch chân 2px vuông.
- **Chân trang:** nền `gray-50`, viền trên 1px, chữ 14px `gray-600`; gồm miễn trừ trách nhiệm, nguồn dữ liệu tỷ giá, link "Phương pháp tính", thông tin đồ án.

### 9.17 Trang quản trị
- Dùng cùng token; mật độ cao hơn: control `sm`, hàng bảng 40px, padding thẻ 12px.
- Bố cục: thanh bên trái 240px (nền `gray-50`, mục đang chọn nền `blue-50` + chữ `blue-700`, **không bo góc**), nội dung bên phải.
- Hành động nguy hiểm (xóa, thu hồi giấy phép) luôn mở modal xác nhận; nút `danger`.

### 9.18 Phiếu so sánh (ảnh PNG 1080×1350)
- Nền trắng, khung ngoài `--r-container` (4px), dải trên cao 120px nền `--c-action` chứa logo chữ trắng và tiêu đề "Phiếu so sánh chuyển tiền".
- Thân phiếu: "Gửi 100.000 ¥" (h1) → **"Người nhà nhận 16.962.126 đ"** (80px/700) → bảng 4 dòng (Kênh, Phí, Tỷ giá, Dự kiến về) với đường kẻ 1px → dòng so sánh "Hơn kênh thứ 2: 20.126 đ" màu `--c-success`.
- Chân phiếu: mã QR **vuông** 200px + dòng caption miễn trừ trách nhiệm. Chữ nhỏ nhất 28px.

---

## 10. Nội dung & định dạng số

| Loại | Định dạng | Ví dụ |
|---|---|---|
| VND | Dấu chấm phân cách nghìn, khoảng trắng hẹp + "đ" | `16.962.126 đ` |
| Ngoại tệ | Dấu chấm phân cách nghìn + ký hiệu | `100.000 ¥`, `1.500.000 ₩`, `500 US$` |
| Tỷ giá | 2 chữ số thập phân, dấu phẩy | `172,00` |
| Phần trăm | 2 chữ số thập phân, dấu phẩy | `1,50%` |
| Số âm/chênh lệch | Dấu trừ thật `−` (U+2212) | `−20.126 đ` |
| Ước lượng | Dấu `~` và làm tròn nghìn | `~258.000 đ` |
| Thời gian | Giờ nước gửi + giờ VN | `21:00 JST (19:00 giờ VN)` |
| Ngày | `Thứ Hai, 21/06` | |
| Cập nhật | Tương đối + tuyệt đối khi chạm | `Cập nhật 12 phút trước` |

**Giọng văn:** xưng "bạn"; câu ngắn; bắt đầu bằng lợi ích ("Nhận nhiều hơn 20.126 đ"); tránh thuật ngữ ("mid-market" → "tỷ giá thị trường"); không phóng đại ("rẻ nhất thế giới"); không khuyên đầu tư ("sẽ tăng").

---

## 11. Triển khai trong code

### 11.1 Design token
Toàn bộ token nằm trong [design/tokens.css](design/tokens.css). Khi dựng dự án, chép file này vào `static/css/tokens.css` và import trước Tailwind.

### 11.2 Cấu hình Tailwind

```js
// tailwind.config.js
module.exports = {
  content: ["./templates/**/*.html"],
  theme: {
    borderRadius: {                 // ghi đè hoàn toàn: mặc định vuông
      none: "0", DEFAULT: "0",
      container: "4px",
      full: "9999px",
    },
    extend: {
      colors: {
        brand: "var(--c-brand)",
        action: { DEFAULT: "var(--c-action)", hover: "var(--c-action-hover)", active: "var(--c-action-active)", subtle: "var(--c-action-subtle)" },
        ink: { DEFAULT: "var(--c-text)", 2: "var(--c-text-2)", disabled: "var(--c-text-disabled)" },
        line: { DEFAULT: "var(--c-border)", strong: "var(--c-border-strong)" },
        surface: { DEFAULT: "var(--c-bg)", subtle: "var(--c-bg-subtle)", muted: "var(--c-bg-muted)" },
        success: { DEFAULT: "var(--c-success)", bg: "var(--c-success-bg)" },
        danger: { DEFAULT: "var(--c-danger)", strong: "var(--c-danger-strong)", bg: "var(--c-danger-bg)" },
        warning: { DEFAULT: "var(--c-warning)", icon: "var(--c-warning-icon)", bg: "var(--c-warning-bg)" },
      },
      fontFamily: {
        sans: ['"Be Vietnam Pro"', "system-ui", "-apple-system", '"Segoe UI"', "Roboto", "Arial", "sans-serif"],
        mono: ['"JetBrains Mono"', "ui-monospace", "Menlo", "Consolas", "monospace"],
      },
      boxShadow: { 1: "var(--sh-1)", 2: "var(--sh-2)", 3: "var(--sh-3)" },
      maxWidth: { container: "1120px" },
    },
  },
};
```

### 11.3 Kiểm tra tự động trong CI
```bash
# Cấm bo góc ngoài danh sách cho phép
! grep -rEn 'rounded-(sm|md|lg|xl|2xl|3xl)|border-radius:\s*[1-9]' templates/ static/css/ \
  --include='*.html' --include='*.css' | grep -v 'tokens.css'
# Cấm mã màu hex trực tiếp trong template (phải dùng token)
! grep -rEn '#[0-9A-Fa-f]{6}' templates/ --include='*.html'
```

### 11.4 htmx & khả năng tiếp cận
- Vùng kết quả: `<section id="results" aria-live="polite" aria-busy="false">`; htmx bật `aria-busy="true"` khi đang tải.
- Mọi form có `<label for>`; lỗi liên kết bằng `aria-describedby`.
- Thứ tự tab theo thứ tự đọc; có link "Bỏ qua tới kết quả" ở đầu trang.
- Không chỉ dùng màu để truyền tải ý nghĩa: phí ẩn luôn có icon + chữ; trạng thái chọn luôn có icon ✓.

---

## 12. Nên / Không nên

| ✅ Nên | ❌ Không nên |
|---|---|
| Button, ô nhập, tag góc vuông | Bo tròn button kiểu viên thuốc (`rounded-full`) |
| Một nút `primary` nổi bật mỗi vùng | Nhiều nút xanh đậm cạnh nhau |
| Số tiền to, đậm, `tabular-nums` | Số tiền nhỏ hơn nhãn của nó |
| Phân vùng bằng đường kẻ 1px và nền `gray-50` | Đổ bóng đậm cho mọi thẻ |
| Phí ẩn màu đỏ kèm icon và số tiền | Chỉ ghi "tỷ giá kém" không có con số |
| Xanh dương cho hành động/được chọn | Xanh dương cho chữ trang trí hoặc tiêu đề dài |
| Nhãn viết hoa chữ đầu câu | NHÃN IN HOA GIÃN CHỮ |
| Nền `#1877F2` cho dải tiêu đề/logo lớn | Nền `#1877F2` cho nút có chữ 14–16px (thiếu tương phản) |

---

## 13. Checklist duyệt giao diện (dùng khi review pull request)

- [ ] Chỉ dùng token, không có mã màu hex trong template.
- [ ] Button, ô nhập, chip, badge, bảng, alert, thẻ kết quả **góc vuông**; chỉ modal/bottom sheet/phiếu PNG dùng 4px; chỉ radio/avatar/spinner dùng tròn.
- [ ] Mỗi vùng có tối đa một nút `primary`.
- [ ] Hiển thị đúng ở 360px, 768px, 1280px; không cuộn ngang trang.
- [ ] Vùng chạm ≥ 44px; ô nhập chữ 16px.
- [ ] Focus nhìn thấy được (outline 2px `--c-brand`).
- [ ] Độ tương phản đạt §2.3.
- [ ] Số tiền định dạng theo §10, dùng `tabular-nums`.
- [ ] Có trạng thái loading, rỗng, lỗi.
- [ ] Chạy được trong in-app browser của Zalo/Messenger (kiểm tra thực tế trên 1 máy Android và 1 iPhone).
- [ ] Lighthouse mobile: Performance ≥ 85, Accessibility ≥ 95.
