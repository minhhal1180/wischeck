-- Wischeck — lược đồ P1 (SRS §6). PostgreSQL ≥ 14.
-- Mọi cột tiền/tỷ giá dùng numeric(20,6); thời gian lưu UTC (timestamptz).

create table corridors (
    code            text primary key,                -- JP-VN-JPY-VND
    source_country  text not null,
    source_currency text not null,
    target_currency text not null default 'VND',
    source_tz       text not null,                   -- Asia/Tokyo
    default_amount  numeric(20,6) not null,
    status          text not null default 'ACTIVE' check (status in ('ACTIVE', 'INACTIVE'))
);

create table providers (
    id          uuid primary key default gen_random_uuid(),
    slug        text not null unique,
    name        text not null,
    legal_name  text not null default '',
    website_url text not null default '',
    vi_support  text not null default '',
    status      text not null default 'ACTIVE' check (status in ('ACTIVE', 'INACTIVE')),
    created_at  timestamptz not null default now()
);

create table licenses (
    id           uuid primary key default gen_random_uuid(),
    provider_id  uuid not null references providers (id) on delete cascade,
    country      text not null,
    regulator    text not null,
    license_type text not null default '',
    license_no   text not null,
    status       text not null check (status in ('VERIFIED', 'PENDING', 'REVOKED', 'EXPIRED')),
    verified_at  timestamptz,
    expires_at   date,
    source_url   text not null default ''
);
create index licenses_provider_idx on licenses (provider_id);

create table products (
    id              uuid primary key default gen_random_uuid(),
    provider_id     uuid not null references providers (id) on delete cascade,
    corridor_code   text not null references corridors (code),
    pay_in          text not null,
    payout          text not null,
    fee_mode        text not null check (fee_mode in ('DEDUCTED', 'ON_TOP')),
    payout_fee_vnd  numeric(20,6) not null default 0,
    limit_min       numeric(20,6) not null default 1,
    limit_max       numeric(20,6),
    vnd_rounding    text not null default 'FLOOR1' check (vnd_rounding in ('FLOOR1', 'FLOOR1000', 'ROUND1000')),
    schedule        jsonb not null,                  -- eta::ProductSchedule
    cash_payin_info text not null default '',        -- FR-LIC-005
    website_url     text not null default '',
    status          text not null default 'ACTIVE' check (status in ('ACTIVE', 'INACTIVE')),
    under_review    boolean not null default false,
    created_at      timestamptz not null default now()
);
create index products_corridor_idx on products (corridor_code) where status = 'ACTIVE';

-- Biểu phí có phiên bản (FR-ADM-002): bản có valid_from lớn nhất ≤ now() là bản hiệu lực.
create table fee_schedules (
    id          uuid primary key default gen_random_uuid(),
    product_id  uuid not null references products (id) on delete cascade,
    version     int not null,
    valid_from  timestamptz not null,
    tiers       jsonb not null,                      -- Vec<domain::FeeTier>
    created_by  text not null default 'system',
    approved_by text,
    created_at  timestamptz not null default now(),
    unique (product_id, version)
);

create table provider_rates (
    id          bigserial primary key,
    product_id  uuid not null references products (id) on delete cascade,
    captured_at timestamptz not null,
    min_amount  numeric(20,6) not null default 0,
    rate        numeric(20,6) not null check (rate > 0),
    source      text not null check (source in ('PARTNER_FEED', 'PUBLIC_API', 'SCRAPE', 'MANUAL', 'SIMULATED')),
    status      text not null default 'PUBLISHED' check (status in ('PUBLISHED', 'QUARANTINED', 'REJECTED'))
);
create index provider_rates_lookup_idx on provider_rates (product_id, captured_at desc) where status = 'PUBLISHED';

create table mid_rates (
    id          bigserial primary key,
    pair        text not null,                       -- JPY-VND
    captured_at timestamptz not null,
    rate        numeric(20,6) not null check (rate > 0),
    source      text not null,
    unique (pair, captured_at, source)
);
create index mid_rates_pair_idx on mid_rates (pair, captured_at desc);

-- Giá đóng cửa theo ngày (giờ Việt Nam) cho biểu đồ và nhãn xu hướng (FR-RATE-002).
create materialized view mid_rates_1d as
select distinct on (pair, day)
       pair,
       (captured_at at time zone 'Asia/Ho_Chi_Minh')::date as day,
       rate,
       captured_at
from mid_rates
order by pair, day, captured_at desc;
create unique index mid_rates_1d_idx on mid_rates_1d (pair, day);

create table holidays (
    country text not null,
    date    date not null,
    name    text not null,
    primary key (country, date)
);

create table promos (
    id                uuid primary key default gen_random_uuid(),
    product_id        uuid not null references products (id) on delete cascade,
    title             text not null,
    kind              text not null check (kind in ('FEE_WAIVER', 'RATE_BOOST_ABS', 'RATE_BOOST_PCT', 'FIXED_BONUS_VND', 'CASHBACK')),
    value             numeric(20,6) not null default 0,
    code              text,
    new_customer_only boolean not null default false,
    min_amount        numeric(20,6) not null default 0,
    max_amount        numeric(20,6),
    starts_at         timestamptz not null default now(),
    ends_at           timestamptz not null,
    terms             text not null default '',
    source_url        text not null default '',
    status            text not null default 'ACTIVE' check (status in ('ACTIVE', 'UNDER_REVIEW', 'EXPIRED'))
);

create table comparisons (
    id            uuid primary key,
    corridor_code text not null,
    mode          text not null,
    amount        numeric(20,6) not null,
    filters       jsonb not null default '{}',
    apply_promos  boolean not null default false,
    created_at    timestamptz not null default now()
);

create table click_outs (
    id            bigserial primary key,
    comparison_id uuid,
    product_id    uuid not null,
    created_at    timestamptz not null default now()
);

create table price_reports (
    id            bigserial primary key,
    product_id    uuid not null references products (id) on delete cascade,
    comparison_id uuid,
    reason        text not null check (reason in ('RATE_DIFFERENT', 'FEE_DIFFERENT', 'METHOD_UNAVAILABLE', 'OTHER')),
    observed_rate numeric(20,6),
    observed_fee  numeric(20,6),
    note          text not null default '',
    status        text not null default 'OPEN' check (status in ('OPEN', 'RESOLVED', 'REJECTED')),
    created_at    timestamptz not null default now()
);

create table audit_logs (
    id         bigserial primary key,
    actor      text not null,
    action     text not null,
    entity     text not null,
    entity_id  text not null,
    before     jsonb,
    after      jsonb,
    created_at timestamptz not null default now()
);
