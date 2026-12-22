-- Phản hồi "mã dùng được / không dùng được" cho ưu đãi (FR-PRM-003).
create table promo_feedback (
    id         bigserial primary key,
    promo_id   uuid not null references promos (id) on delete cascade,
    works      boolean not null,
    created_at timestamptz not null default now()
);
create index promo_feedback_idx on promo_feedback (promo_id, created_at desc);
