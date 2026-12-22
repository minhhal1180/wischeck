//! Phiếu so sánh gửi người nhà (F13, FR-CARD-001…004): SVG → PNG 1080×1350 bằng resvg.

use qrcode::{Color, QrCode};
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

/// Dữ liệu đã định dạng sẵn để in lên phiếu.
pub struct CardData {
    pub sent: String,
    pub recipient_label: String,
    pub receive: String,
    pub provider: String,
    pub pay_in: String,
    pub payout: String,
    pub fee: String,
    pub rate: String,
    pub eta: String,
    pub vs_second: Option<String>,
    pub url: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn fontdb(font_dir: &str) -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_fonts_dir(font_dir);
        if db.is_empty() {
            tracing::warn!(
                dir = font_dir,
                "không tìm thấy font cho phiếu, dùng font hệ thống"
            );
            db.load_system_fonts();
        }
        Arc::new(db)
    })
    .clone()
}

/// Mã QR dạng các ô vuông SVG (quy chuẩn §9.18: QR vuông).
fn qr_svg(url: &str, x: u32, y: u32, size: u32) -> String {
    let Ok(code) = QrCode::new(url.as_bytes()) else {
        return String::new();
    };
    let w = u32::try_from(code.width()).unwrap_or(1);
    let quiet = 2;
    let cell = (size / (w + quiet * 2)).max(1);
    let total = cell * (w + quiet * 2);
    let mut out =
        format!(r##"<rect x="{x}" y="{y}" width="{total}" height="{total}" fill="#FFFFFF"/>"##);
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == Color::Dark {
            let i = u32::try_from(i).unwrap_or(0);
            let (cx, cy) = (i % w, i / w);
            out.push_str(&format!(
                r##"<rect x="{}" y="{}" width="{cell}" height="{cell}" fill="#1C1E21"/>"##,
                x + (cx + quiet) * cell,
                y + (cy + quiet) * cell
            ));
        }
    }
    out
}

pub fn svg(d: &CardData) -> String {
    let row = |y: u32, k: &str, v: &str| {
        format!(
            r##"<text x="80" y="{y}" font-size="34" fill="#65676B">{}</text><text x="1000" y="{y}" font-size="34" font-weight="600" fill="#1C1E21" text-anchor="end">{}</text><rect x="80" y="{}" width="920" height="2" fill="#E4E6EB"/>"##,
            esc(k),
            esc(v),
            y + 28
        )
    };
    let title = if d.recipient_label.trim().is_empty() {
        "Người nhà nhận".to_string()
    } else {
        format!("{} nhận", d.recipient_label.trim())
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1350" viewBox="0 0 1080 1350" font-family="Be Vietnam Pro">
<rect width="1080" height="1350" rx="4" fill="#FFFFFF"/>
<rect width="1080" height="150" fill="#166FE5"/>
<rect x="80" y="58" width="16" height="16" fill="#FFFFFF"/>
<text x="110" y="76" font-size="40" font-weight="700" fill="#FFFFFF">wischeck</text>
<text x="80" y="122" font-size="30" fill="#FFFFFF">Phiếu so sánh chuyển tiền</text>
<text x="80" y="250" font-size="40" font-weight="600" fill="#1C1E21">Gửi {sent}</text>
<text x="80" y="320" font-size="34" fill="#65676B">{title}</text>
<text x="80" y="420" font-size="88" font-weight="700" fill="#1C1E21">{receive}</text>
{r1}{r2}{r3}{r4}{r5}{r6}
{vs}
{qr}
<text x="320" y="1150" font-size="28" fill="#65676B">Quét mã để xem lại so sánh</text>
<text x="320" y="1192" font-size="28" fill="#65676B">với tỷ giá mới nhất.</text>
<text x="80" y="1300" font-size="26" fill="#65676B">Dự án học thuật — số liệu ước tính, kiểm tra lại trên ứng dụng trước khi gửi.</text>
</svg>"##,
        sent = esc(&d.sent),
        title = esc(&title),
        receive = esc(&d.receive),
        r1 = row(520, "Kênh", &d.provider),
        r2 = row(600, "Nộp tiền", &d.pay_in),
        r3 = row(680, "Nhận qua", &d.payout),
        r4 = row(760, "Phí", &d.fee),
        r5 = row(840, "Tỷ giá", &d.rate),
        r6 = row(920, "Dự kiến về", &d.eta),
        vs = d
            .vs_second
            .as_ref()
            .map(|v| format!(r##"<text x="80" y="1010" font-size="34" font-weight="600" fill="#1A7F37">{}</text>"##, esc(v)))
            .unwrap_or_default(),
        qr = qr_svg(&d.url, 80, 1050, 210),
    )
}

/// Render PNG. Chạy trong `spawn_blocking` vì là tác vụ CPU.
pub fn render_png(d: &CardData, font_dir: &str) -> anyhow::Result<Vec<u8>> {
    let opt = usvg::Options {
        fontdb: fontdb(font_dir),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg(d), &opt)?;
    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| anyhow::anyhow!("không tạo được ảnh"))?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    Ok(pixmap.encode_png()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_escapes_user_text() {
        let d = CardData {
            sent: "100.000 ¥".into(),
            recipient_label: "<Mẹ & Bố>".into(),
            receive: "16.962.126 đ".into(),
            provider: "Demo B".into(),
            pay_in: "Chuyển khoản".into(),
            payout: "Tài khoản ngân hàng VN".into(),
            fee: "980 ¥".into(),
            rate: "171,30".into(),
            eta: "trước 12:40 hôm nay".into(),
            vs_second: Some("Hơn kênh thứ 2: 20.126 đ".into()),
            url: "https://example.com/c/1".into(),
        };
        let s = svg(&d);
        assert!(s.contains("&lt;Mẹ &amp; Bố&gt; nhận"));
        assert!(!s.contains("<Mẹ"));
        assert!(s.contains("16.962.126 đ"));
    }
}
