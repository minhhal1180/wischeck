-- Logo nhận diện nhà cung cấp (ảnh lưu trong static/img/providers, lấy từ biểu tượng chính thức của hãng).
alter table providers add column logo_url text not null default '';
