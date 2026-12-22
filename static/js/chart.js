// Biểu đồ tỷ giá (quy chuẩn §9.15) — SVG thuần, không thư viện.
{
  const box = document.getElementById("chart");
  const svg = document.getElementById("svg");
  const sub = document.getElementById("ch-sub");
  const pair = box.dataset.pair;
  const nf = (x, d = 2) => Number(x).toLocaleString("vi-VN", { minimumFractionDigits: d, maximumFractionDigits: d });
  let data = null;

  function draw() {
    if (!data || !data.points.length) { svg.innerHTML = ""; return; }
    const W = svg.clientWidth || 600, H = 260, L = 52, R = 12, T = 14, B = 30;
    const pts = data.points.map(p => ({ t: p.t, v: Number(p.rate) }));
    const vals = pts.map(p => p.v);
    const lo = Math.min(...vals), hi = Math.max(...vals), pad = (hi - lo) * 0.15 || 0.5;
    const y0 = lo - pad, y1 = hi + pad;
    const x = i => L + (pts.length === 1 ? 0 : i * (W - L - R) / (pts.length - 1));
    const y = v => T + (y1 - v) * (H - T - B) / (y1 - y0);
    const avg = Number(data.stats.avg);
    const ticks = [y0 + pad, (y0 + y1) / 2, y1 - pad];
    const line = pts.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(p.v).toFixed(1)}`).join("");
    const area = `${line}L${x(pts.length - 1)},${H - B}L${x(0)},${H - B}Z`;
    const labelIdx = [0, Math.floor((pts.length - 1) / 2), pts.length - 1];
    const dd = s => { const [, m, d] = s.split("-"); return `${d}/${m}`; };
    svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
    svg.innerHTML =
      ticks.map(t => `<line x1="${L}" x2="${W - R}" y1="${y(t)}" y2="${y(t)}" stroke="var(--gray-200)"/><text x="${L - 8}" y="${y(t) + 4}" text-anchor="end" font-size="13" fill="var(--gray-600)">${nf(t)}</text>`).join("") +
      labelIdx.map((i, k) => `<text x="${x(i)}" y="${H - 8}" text-anchor="${k === 0 ? "start" : k === 2 ? "end" : "middle"}" font-size="13" fill="var(--gray-600)">${dd(pts[i].t)}</text>`).join("") +
      `<path d="${area}" fill="rgba(24,119,242,.08)"/>` +
      `<line x1="${L}" x2="${W - R}" y1="${y(avg)}" y2="${y(avg)}" stroke="var(--gray-500)" stroke-dasharray="4 4"/>` +
      `<path d="${line}" fill="none" stroke="var(--c-brand)" stroke-width="2"/>` +
      `<rect x="${x(pts.length - 1) - 4}" y="${y(pts[pts.length - 1].v) - 4}" width="8" height="8" fill="var(--c-brand)"/>`;
  }

  async function load(range) {
    sub.textContent = "Đang tải…";
    try {
      const r = await fetch(`/api/v1/rates/mid/history?pair=${encodeURIComponent(pair)}&range=${range}`);
      if (!r.ok) throw new Error(r.status);
      data = await r.json();
      if (!data.stats) { sub.textContent = "Chưa có dữ liệu tỷ giá."; svg.innerHTML = ""; return; }
      const s = data.stats, dev = Number(s.current_vs_avg_pct);
      sub.textContent = `Hiện tại ${nf(s.current)} · TB kỳ ${nf(s.avg)} (${dev >= 0 ? "+" : "−"}${nf(Math.abs(dev))}%) · cao nhất ${nf(s.max)} · thấp nhất ${nf(s.min)}`;
      draw();
    } catch (e) {
      sub.textContent = "Không tải được dữ liệu. Thử lại sau.";
    }
  }

  document.querySelectorAll('input[name="rg"]').forEach(r => r.addEventListener("change", () => load(r.value)));
  const ro = new ResizeObserver(draw);
  ro.observe(svg);
  load("30d");
}
