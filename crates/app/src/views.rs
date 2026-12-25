//! Phần dùng chung của mọi trang HTML.

use askama::Template;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

/// Thông tin thanh điều hướng + CSRF, có mặt trong mọi trang (template `base.html`).
#[derive(Debug, Clone)]
pub struct Nav {
    pub user_label: Option<String>,
    pub is_staff: bool,
    /// Có mở tài khoản thành viên không (`ACCOUNTS_ENABLED`).
    pub accounts: bool,
    pub csrf: String,
    /// Mục đang chọn: compare | chart | tools | account | admin | promos | guides | check | login
    pub current: &'static str,
    pub demo: bool,
}

pub fn render<T: Template>(t: &T) -> Response {
    match t.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "lỗi render template");
            (StatusCode::INTERNAL_SERVER_ERROR, "Lỗi hiển thị trang").into_response()
        }
    }
}

#[derive(Template)]
#[template(path = "message.html")]
pub struct MessagePage {
    pub nav: Nav,
    pub title: String,
    pub message: String,
    pub back_url: String,
}

/// Trang thông báo đơn giản (404, lỗi, xác nhận).
pub fn message(
    nav: Nav,
    status: StatusCode,
    title: &str,
    message: &str,
    back_url: &str,
) -> Response {
    let mut res = render(&MessagePage {
        nav,
        title: title.into(),
        message: message.into(),
        back_url: back_url.into(),
    });
    *res.status_mut() = status;
    res
}

/// Một lựa chọn trong `<select>`.
#[derive(Debug, Clone)]
pub struct Opt {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

pub fn opts(items: &[(&str, &str)], selected: &str) -> Vec<Opt> {
    items
        .iter()
        .map(|(v, l)| Opt {
            value: (*v).into(),
            label: (*l).into(),
            selected: *v == selected,
        })
        .collect()
}
