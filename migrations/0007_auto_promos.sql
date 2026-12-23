-- Nguồn của ưu đãi: MANUAL nhập trong /admin, AUTO đọc từ chính trang của hãng khi kéo tỷ giá.
alter table promos add column origin text not null default 'MANUAL' check (origin in ('MANUAL', 'AUTO'));
create unique index promos_auto_idx on promos (product_id, title) where origin = 'AUTO';
