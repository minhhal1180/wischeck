-- Thứ tự hiển thị hành lang trong ô "Chuyển từ" (JP, KR, CN...).
alter table corridors add column sort_order int not null default 100;

-- Điều kiện sử dụng đặc biệt của một sản phẩm (ví dụ: chỉ người nước ngoài có hồ sơ thuế, chỉ
-- chuyển vào tài khoản đứng tên mình), hiển thị trên thẻ kết quả.
alter table products add column notice text not null default '';
