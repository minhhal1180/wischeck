-- Tỷ giá niêm yết của ngân hàng Việt Nam (nguồn công khai, ví dụ XML của Vietcombank).
-- Dùng làm mốc tham khảo "nếu đổi qua ngân hàng"; không trộn vào tỷ giá thị trường (mid_rates).
create table bank_rates (
    id           bigserial primary key,
    bank         text not null,                      -- VIETCOMBANK
    currency     text not null,                      -- JPY
    captured_at  timestamptz not null,
    buy_cash     numeric(20,6),
    buy_transfer numeric(20,6) not null check (buy_transfer > 0),
    sell         numeric(20,6),
    source_url   text not null default '',
    unique (bank, currency, captured_at)
);
create index bank_rates_lookup_idx on bank_rates (bank, currency, captured_at desc);
