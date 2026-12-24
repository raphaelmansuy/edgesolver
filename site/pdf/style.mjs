export const css = (font) => `
@font-face{font-family:Fredoka;src:${font("fredoka.woff2")};font-weight:500 700}
@font-face{font-family:Atkinson;src:${font("atkinson.woff2")};font-weight:400 700}
@font-face{font-family:Mono;src:${font("atkinson-mono.woff2")};font-weight:400 700}
@page{size:210mm 297mm;margin:0}
:root{--ink:#1b2245;--soft:#3d466d;--sky:#cfeafc;--pale:#eaf5fd;--sun:#ffc629;--coral:#ff6a4d;--blue:#1f56d0;--green:#0b7a5e;--red:#b01826;--line:#cfdcee}
*{box-sizing:border-box;margin:0;padding:0;animation:none!important;-webkit-print-color-adjust:exact;print-color-adjust:exact}
.smoke{display:none}
html,body{background:#fff;color:var(--ink);font:400 10.6pt/1.5 Atkinson}
h1,h2,h3,strong.big,.f{font-family:Fredoka;font-weight:600;line-height:1.14}
b,strong{font-weight:700}
a{color:var(--blue);text-decoration-thickness:.6pt;text-underline-offset:1.5pt}
.page{position:relative;width:210mm;height:297mm;padding:19mm 18mm 20mm;overflow:hidden;break-after:page;break-inside:avoid}
.page:last-child{break-after:auto}
.foot{position:absolute;left:18mm;right:18mm;bottom:9.5mm;display:flex;justify-content:space-between;font-size:8.6pt;color:var(--soft)}
.foot a{color:inherit;text-decoration:none}
.page h1{font-size:27pt;margin-bottom:4.5mm;text-wrap:balance}
.page h2{font-size:15pt;margin:7mm 0 2.4mm}
.page h3{font-size:11.6pt;margin-bottom:1mm}
.page p+p{margin-top:2.6mm}
.lead{font-size:13pt;line-height:1.45;max-width:158mm;margin-bottom:6mm}
.narrow{max-width:140mm}
sup{line-height:0;font-size:7.5pt}
ul,ol{padding-left:5.5mm}li{margin-bottom:1.5mm}li::marker{color:var(--blue);font-weight:700}
.two{display:grid;grid-template-columns:1fr 1fr;gap:8mm}
.side{display:grid;grid-template-columns:1fr 54mm;gap:9mm;align-items:start}
.panel{background:var(--pale);border-radius:4.5mm;padding:5mm 6mm}
.panel.sun{background:#fff1c4}.panel.ink{background:var(--ink);color:#fff}.panel.ink a{color:#ffd86b}.panel.green{background:#d9f3e9}.panel.red{background:#ffe3dc}
.panel h2:first-child,.panel h3:first-child{margin-top:0}
.small{font-size:9.2pt;line-height:1.45;color:var(--soft)}
table{border-collapse:collapse;width:100%;font-size:9.8pt;line-height:1.35}
th{font-family:Fredoka;font-weight:600;text-align:left;border-bottom:1pt solid var(--ink);padding:1.4mm 2.4mm 1.4mm 0;vertical-align:bottom}
td{border-bottom:.6pt solid var(--line);padding:1.65mm 2.4mm 1.65mm 0;vertical-align:top}
.n{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}th.n:last-child,td.n:last-child{padding-right:0}
tr.sum td{font-weight:700;border-bottom:0;border-top:1pt solid var(--ink)}
code,pre{font-family:Mono;font-size:8.9pt}
pre{background:var(--ink);color:#eef4ff;border-radius:3mm;padding:3.4mm 4.4mm;line-height:1.5;white-space:pre-wrap;overflow-wrap:anywhere;margin:2mm 0 2.6mm}
p code,li code,td code{background:#e6eefb;border-radius:1mm;padding:.1mm 1.1mm}.panel code{background:#fff}
.good{color:var(--green);font-weight:700}.bad{color:var(--red);font-weight:700}

.cover{background:var(--sky);padding:17mm 16mm 0}
.cover .brand{display:flex;align-items:center;gap:3mm;font:600 17pt Fredoka}.cover .brand svg{width:11mm}
.cover h1{font-size:54pt;line-height:1;margin:9mm 0 6mm;max-width:180mm;letter-spacing:-.4pt}
.cover .sub{font-size:17.5pt;line-height:1.36;max-width:160mm}
.cover .scene{position:absolute;left:-1mm;top:112mm;width:212mm}
.cover .by{position:absolute;left:16mm;right:16mm;bottom:11mm;display:flex;justify-content:space-between;align-items:flex-end;font-size:11.5pt}.cover .by b{font:600 15pt Fredoka;display:block}

.facts{display:grid;grid-template-columns:repeat(3,1fr);gap:5mm;margin:1mm 0 7mm}
.facts div{border-radius:4.5mm;padding:5mm 5.5mm;color:#fff;background:var(--blue)}.facts div:nth-child(2){background:#b5321c}.facts div:nth-child(3){background:var(--green)}
.facts strong{display:block;font:600 21pt/1.1 Fredoka;margin-bottom:1.6mm}.facts p{font-size:9.9pt;line-height:1.4}
.toc{list-style:none;padding:0}.toc li{display:flex;align-items:baseline;gap:2.5mm;margin:0;padding:1.75mm 0;border-bottom:.6pt solid var(--line)}.toc li b{font:600 10.8pt Fredoka;flex:1}.toc li span{font-variant-numeric:tabular-nums}.toc a{color:inherit;text-decoration:none;display:contents}

.mail{display:grid;grid-template-columns:1fr 1fr;gap:4.5mm 5mm;margin-bottom:5.5mm}
.mail div{position:relative;display:grid;grid-template-columns:12.5mm 1fr;gap:3mm;background:var(--pale);border-radius:4.5mm;padding:3.8mm 4.6mm 4mm 3.8mm}
.mail .face{width:12.5mm}.mail p{font-size:9.9pt;line-height:1.42}.mail h3{font-size:10.8pt;display:flex;justify-content:space-between}.mail time{font:400 8.8pt Atkinson;color:var(--soft)}
.mail .boss{grid-column:1/-1;background:var(--ink);color:#fff}.mail .boss time{color:#c9d5f2}

.bars{display:grid;gap:2.6mm;margin:2mm 0 5mm}.bars>div{display:grid;grid-template-columns:52mm 1fr 25mm;gap:4mm;align-items:center}
.bars b{font:600 11pt/1.2 Fredoka}.bars small{display:block;font:400 8.8pt/1.3 Atkinson;color:var(--soft)}
.bars i{display:block;height:9.4mm;background:#eef2fa;border-radius:2.2mm;position:relative}.bars u{position:absolute;inset:0 auto 0 0;border-radius:2.2mm;background:#a9b6d8;text-decoration:none}.bars .top u{background:var(--sun)}.bars .neg u{background:#e8806b}
.bars.tight{gap:1.7mm;margin:0 0 3mm}.bars.tight>div{grid-template-columns:11mm 1fr 25mm;gap:2mm}.bars.tight i{height:6.4mm}.bars.tight strong{font-size:11pt}
.bars strong{font:600 12.4pt Fredoka;text-align:right;white-space:nowrap}

.dots{display:inline-flex;gap:1.3mm;vertical-align:-.4mm}.dots i{width:4.3mm;height:4.3mm;border-radius:50%;border:.7mm solid var(--green)}.dots .y{background:var(--green)}.dots .m{background:#fff;border-color:#c98a00}.dots .x{background:var(--red);border-color:var(--red)}.dots .o{border-color:#a9b6d8;border-style:dashed}
.why{display:grid;gap:4mm}.why>div{display:grid;grid-template-columns:15mm 1fr;gap:5mm;align-items:start}.why svg{width:15mm}.why h2{margin:0 0 1mm;font-size:14pt}
.trio{display:grid;grid-template-columns:1fr 9mm 1fr 9mm 1fr;align-items:center;gap:1.5mm;margin:1mm 0 6mm}.trio>div{background:var(--pale);border-radius:4.5mm;padding:4mm;text-align:center;height:100%}.trio>div.k{background:var(--ink);color:#fff}.trio .pic{height:31mm;display:flex;align-items:center;justify-content:center}.trio .robot{height:31mm}.trio .face{width:21mm;margin:0 -2mm}.trio .cube{width:25mm}.trio p{font-size:9.8pt;line-height:1.4}.trio h3{font-size:13.5pt;margin-top:1.5mm}.trio>svg{width:9mm}
.tag{display:inline-block;font:600 8.4pt Fredoka;border-radius:1.4mm;padding:.5mm 1.9mm;vertical-align:1pt;margin-left:1.6mm}.tag.t{background:#d9f3e9;color:#075b45}.tag.d{background:#fff1c4;color:#6b4a00}
.connect h2{margin:4.6mm 0 1.2mm;font-size:13pt}.connect pre{margin:1.4mm 0 1.6mm}
.say{border-radius:4.5mm;padding:4.4mm 5.4mm;background:var(--sun);border-bottom-left-radius:1mm;margin-bottom:4mm}.reply{border-radius:4.5mm;padding:4.4mm 5.4mm;background:var(--pale);border-bottom-right-radius:1mm;margin-bottom:4mm}.say h3,.reply h3{font-size:10pt;color:var(--soft)}.say h3{color:#5c4300}
.curve text{font-family:Atkinson;font-size:12px;fill:#3d466d}.curve .v{font-family:Fredoka;font-weight:600;font-size:14px;fill:#1b2245}
.where td:first-child{font-family:Fredoka;font-weight:600;width:31mm}
.about{display:grid;grid-template-columns:50mm 1fr;gap:9mm;align-items:start;margin-bottom:6mm}.about img{width:50mm;height:50mm;border-radius:5mm;object-fit:cover}
.cta{display:grid;grid-template-columns:1fr 42mm;gap:8mm;align-items:center;background:var(--ink);color:#fff;border-radius:6mm;padding:8mm 9mm}.cta h2{text-wrap:balance;font-size:23pt;margin:0 0 3mm}.cta svg{width:42mm;border-radius:3mm;display:block}.cta a{color:#ffd86b;font:600 13.5pt Fredoka}.cta li::marker{color:#ffd86b}
.refs li{font-size:9.4pt;line-height:1.42;margin-bottom:1.7mm}
`;
