// 瞬语 — 复古对讲机 UI（iOS 16 水晶风格初版）构建脚本
// 用法：node build-screens.mjs
// 生成：screens/style.css、screens/01~05*.html、assets/icons/*.svg、assets/bg-metal.svg、assets/app-icon.svg、mockup.html
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SCREENS = path.join(__dirname, 'screens');
const ASSETS = path.join(__dirname, 'assets');
const ICONS_DIR = path.join(ASSETS, 'icons');
for (const d of [SCREENS, ASSETS, ICONS_DIR]) fs.mkdirSync(d, { recursive: true });

/* ------------------------------------------------------------------ */
/* 图标（24 网格、线性、无 emoji）                                       */
/* ------------------------------------------------------------------ */
const ICONS = {
  tune: '<path d="M4 7h16M4 12h16M4 17h16"/><circle cx="9" cy="7" r="2.2" fill="currentColor" stroke="none"/><circle cx="15" cy="12" r="2.2" fill="currentColor" stroke="none"/><circle cx="7.6" cy="17" r="2.2" fill="currentColor" stroke="none"/>',
  history: '<circle cx="12" cy="12" r="8.2"/><path d="M12 7.6V12l3.1 1.9"/>',
  retry: '<path d="M19.4 12a7.4 7.4 0 1 1-2.2-5.25"/><path d="M19.4 4.6v4.1h-4.1"/>',
  send: '<path d="M4 12h12"/><path d="M11 7l5 5-5 5"/><path d="M19 5v14"/>',
  scan: '<path d="M4 9V5.8A1.8 1.8 0 0 1 5.8 4H9"/><path d="M15 4h3.2A1.8 1.8 0 0 1 20 5.8V9"/><path d="M20 15v3.2a1.8 1.8 0 0 1-1.8 1.8H15"/><path d="M9 20H5.8A1.8 1.8 0 0 1 4 18.2V15"/><path d="M4 12h16"/>',
  chevron: '<path d="M9 5l7 7-7 7"/>',
  back: '<path d="M15 5l-7 7 7 7"/>',
  check: '<path d="M5 12.6l4.4 4.4L19 6.8"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  monitor: '<rect x="3.5" y="4.5" width="17" height="11.5" rx="2"/><path d="M9 20h6M12 16v4"/>',
  mic: '<rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0"/><path d="M12 18v3"/><path d="M8.5 21h7"/>',
  wave: '<path d="M3 12h2l2-5 3 10 3-14 3 14 3-10 2 5h2"/>',
};

function svgIcon(name, cls = '', size = 20, color = 'currentColor') {
  return `<svg class="ic ${cls}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`;
}

// 导出独立 SVG 图标文件
for (const [name, inner] of Object.entries(ICONS)) {
  const file = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#EFE7D4" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${inner}</svg>\n`;
  fs.writeFileSync(path.join(ICONS_DIR, `${name}.svg`), file, 'utf8');
}

/* ------------------------------------------------------------------ */
/* 背景素材 bg-metal.svg                                               */
/* ------------------------------------------------------------------ */
const bgSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="390" height="844" viewBox="0 0 390 844" preserveAspectRatio="xMidYMid slice">
  <defs>
    <linearGradient id="base" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#1d2922"/>
      <stop offset=".42" stop-color="#151e19"/>
      <stop offset="1" stop-color="#0d1310"/>
    </linearGradient>
    <radialGradient id="topLight" cx="50%" cy="-6%" r="80%">
      <stop offset="0" stop-color="#ffe4b4" stop-opacity=".17"/>
      <stop offset=".42" stop-color="#ffe4b4" stop-opacity=".04"/>
      <stop offset="1" stop-color="#000" stop-opacity="0"/>
    </radialGradient>
    <pattern id="brushed" width="7" height="844" patternUnits="userSpaceOnUse">
      <rect x="0" width="1" height="844" fill="#ffffff" opacity=".028"/>
      <rect x="2" width="1" height="844" fill="#000000" opacity=".12"/>
      <rect x="5" width="1" height="844" fill="#ffffff" opacity=".016"/>
    </pattern>
    <filter id="noise" x="0" y="0" width="100%" height="100%">
      <feTurbulence type="fractalNoise" baseFrequency="0.82" numOctaves="2" stitchTiles="stitch" result="n"/>
      <feColorMatrix in="n" type="matrix" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .055 0"/>
    </filter>
    <radialGradient id="vig" cx="50%" cy="45%" r="78%">
      <stop offset=".52" stop-color="#000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000" stop-opacity=".55"/>
    </radialGradient>
  </defs>
  <rect width="390" height="844" fill="url(#base)"/>
  <rect width="390" height="844" fill="url(#brushed)"/>
  <rect width="390" height="844" fill="url(#topLight)"/>
  <rect width="390" height="844" filter="url(#noise)"/>
  <rect width="390" height="844" fill="url(#vig)"/>
</svg>
`;
fs.writeFileSync(path.join(ASSETS, 'bg-metal.svg'), bgSvg, 'utf8');

/* ------------------------------------------------------------------ */
/* App 图标 app-icon.svg（1024，full-bleed，iOS 自行切圆角）            */
/* ------------------------------------------------------------------ */
const holes = [];
const cx = 512, cy = 424, R = 150;
for (let y = 274; y <= 574; y += 29) {
  for (let x = 362; x <= 662; x += 29) {
    if (Math.hypot(x - cx, y - cy) <= R - 9) {
      holes.push(`<circle cx="${x}" cy="${y}" r="8.4" fill="#070a08"/><circle cx="${x - 2}" cy="${y - 2}" r="1.3" fill="#ffffff" opacity=".10"/>`);
    }
  }
}
const appIconSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="ibg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#26362d"/>
      <stop offset=".52" stop-color="#18231d"/>
      <stop offset="1" stop-color="#0d1411"/>
    </linearGradient>
    <pattern id="ilines" width="7" height="1024" patternUnits="userSpaceOnUse">
      <rect x="0" width="1.4" height="1024" fill="#ffffff" opacity=".035"/>
      <rect x="3.5" width="1.4" height="1024" fill="#000000" opacity=".18"/>
    </pattern>
    <linearGradient id="ipanel" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#f7f0de"/>
      <stop offset=".55" stop-color="#e8dcc2"/>
      <stop offset="1" stop-color="#c9b996"/>
    </linearGradient>
    <linearGradient id="ibrass" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#f6dcaa"/>
      <stop offset=".28" stop-color="#c99d60"/>
      <stop offset=".58" stop-color="#8a663a"/>
      <stop offset=".82" stop-color="#e2c08a"/>
      <stop offset="1" stop-color="#87633a"/>
    </linearGradient>
    <radialGradient id="ihole" cx="38%" cy="32%" r="75%">
      <stop offset="0" stop-color="#1d2822"/>
      <stop offset="1" stop-color="#050806"/>
    </radialGradient>
    <radialGradient id="imetal" cx="34%" cy="26%" r="88%">
      <stop offset="0" stop-color="#545b4d"/>
      <stop offset=".5" stop-color="#323a31"/>
      <stop offset="1" stop-color="#161b17"/>
    </radialGradient>
    <radialGradient id="iglass" cx="32%" cy="20%" r="85%">
      <stop offset="0" stop-color="#ffffff" stop-opacity=".85"/>
      <stop offset=".32" stop-color="#ffffff" stop-opacity=".10"/>
      <stop offset="1" stop-color="#000000" stop-opacity=".18"/>
    </radialGradient>
    <linearGradient id="iamber" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffd08c"/>
      <stop offset=".5" stop-color="#ffa94e"/>
      <stop offset="1" stop-color="#e58b2e"/>
    </linearGradient>
    <radialGradient id="ivig" cx="50%" cy="45%" r="80%">
      <stop offset=".55" stop-color="#000" stop-opacity="0"/>
      <stop offset="1" stop-color="#000" stop-opacity=".45"/>
    </radialGradient>
    <filter id="isoft" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="22"/></filter>
    <clipPath id="igrille"><circle cx="512" cy="424" r="150"/></clipPath>
  </defs>
  <rect width="1024" height="1024" fill="url(#ibg)"/>
  <rect width="1024" height="1024" fill="url(#ilines)"/>
  <ellipse cx="512" cy="40" rx="560" ry="280" fill="#ffe4b4" opacity=".10" filter="url(#isoft)"/>
  <!-- 机身面板 -->
  <rect x="262" y="206" width="500" height="632" rx="86" fill="#000" opacity=".5" filter="url(#isoft)"/>
  <rect x="262" y="190" width="500" height="632" rx="86" fill="url(#ipanel)"/>
  <rect x="264" y="192" width="496" height="628" rx="84" fill="none" stroke="#ffffff" stroke-opacity=".55" stroke-width="3"/>
  <rect x="288" y="216" width="448" height="580" rx="64" fill="none" stroke="#8a7a5e" stroke-opacity=".38" stroke-width="2"/>
  <!-- 扬声器格栅 -->
  <circle cx="512" cy="424" r="158" fill="url(#ibrass)"/>
  <circle cx="512" cy="424" r="158" fill="none" stroke="#ffffff" stroke-opacity=".35" stroke-width="3"/>
  <circle cx="512" cy="424" r="147" fill="url(#imetal)"/>
  <g clip-path="url(#igrille)">
    ${holes.join('\n    ')}
  </g>
  <circle cx="512" cy="424" r="150" fill="url(#iglass)" opacity=".5"/>
  <circle cx="512" cy="424" r="150" fill="none" stroke="#000" stroke-opacity=".5" stroke-width="5"/>
  <!-- PTT 键 -->
  <rect x="356" y="630" width="312" height="78" rx="39" fill="#151c18"/>
  <rect x="366" y="640" width="292" height="58" rx="29" fill="url(#iamber)"/>
  <rect x="366" y="640" width="292" height="26" rx="13" fill="#ffffff" opacity=".28"/>
  <text x="512" y="678" text-anchor="middle" font-family="Bahnschrift, 'Segoe UI', sans-serif" font-size="29" font-weight="700" letter-spacing="14" fill="#33240f">PTT</text>
  <text x="512" y="756" text-anchor="middle" font-family="'Microsoft YaHei UI','PingFang SC',sans-serif" font-size="27" font-weight="700" letter-spacing="16" fill="#3a2c18">瞬语</text>
  <text x="512" y="786" text-anchor="middle" font-family="Bahnschrift, 'Segoe UI', sans-serif" font-size="16" letter-spacing="9" fill="#6b5a3e">SHUNYU · SY-01</text>
  <!-- 四角螺钉 -->
  <g>
    <circle cx="306" cy="236" r="11" fill="url(#ibrass)"/><path d="M299 232l14 8" stroke="#3a2a14" stroke-width="2.4" stroke-linecap="round"/>
    <circle cx="718" cy="236" r="11" fill="url(#ibrass)"/><path d="M711 232l14 8" stroke="#3a2a14" stroke-width="2.4" stroke-linecap="round"/>
    <circle cx="306" cy="780" r="11" fill="url(#ibrass)"/><path d="M299 776l14 8" stroke="#3a2a14" stroke-width="2.4" stroke-linecap="round"/>
    <circle cx="718" cy="780" r="11" fill="url(#ibrass)"/><path d="M711 776l14 8" stroke="#3a2a14" stroke-width="2.4" stroke-linecap="round"/>
  </g>
  <!-- 琥珀指示灯 -->
  <circle cx="700" cy="300" r="11" fill="#ff9b3d"/>
  <circle cx="700" cy="300" r="11" fill="none" stroke="#3a2a12" stroke-opacity=".55" stroke-width="2"/>
  <circle cx="696" cy="296" r="3" fill="#fff" opacity=".6"/>
  <rect width="1024" height="1024" fill="url(#ivig)"/>
</svg>
`;
fs.writeFileSync(path.join(ASSETS, 'app-icon.svg'), appIconSvg, 'utf8');

/* ------------------------------------------------------------------ */
/* 共享样式 style.css                                                  */
/* ------------------------------------------------------------------ */
const css = `:root{
  --bg0:#0f1512; --bg1:#18211c; --bg2:#222d26;
  --ivory:#f0e8d4; --ivory-soft:#d9cdb4; --muted:#a9a18d; --dim:#7d7869;
  --brass:#c69a5d; --brass-hi:#f1d5a2; --brass-lo:#7a5a33;
  --amber:#ff9b3d; --amber-hi:#ffc073; --amber-deep:#d67b24;
  --red:#ff5d50; --green:#63d59a; --yellow:#ffc84a;
  --ink:#2c2113;
  --line: rgba(247,239,219,.16); --line-2: rgba(247,239,219,.30);
  --font-cn: "PingFang SC","Microsoft YaHei UI","Microsoft YaHei","Noto Sans SC",sans-serif;
  --font-tech: "Bahnschrift","DIN Alternate","Consolas","SF Mono",monospace;
}
*{box-sizing:border-box; -webkit-font-smoothing:antialiased; -moz-osx-font-smoothing:grayscale;}
html,body{margin:0; padding:0; width:390px; height:844px; overflow:hidden; background:#101612;}
body{
  font-family:var(--font-cn); color:var(--ivory);
  background:
    radial-gradient(140% 60% at 50% -8%, rgba(255,226,170,.10), transparent 60%),
    radial-gradient(120% 70% at 50% 108%, rgba(0,0,0,.55), transparent 60%),
    url("../assets/bg-metal.svg") center/cover no-repeat,
    #151d18;
  position:relative;
}
body::after{content:""; position:fixed; inset:0; pointer-events:none; z-index:1;
  background: radial-gradient(120% 90% at 50% 45%, transparent 55%, rgba(0,0,0,.42) 100%);}
.screen{position:relative; z-index:2; width:390px; height:844px; padding:0 24px;}
button{font-family:inherit; cursor:pointer;}
.ic{display:block; flex:none;}

/* ---------- 状态栏 ---------- */
.statusbar{height:47px; padding-top:13px; display:flex; align-items:center; justify-content:space-between; font-family:var(--font-tech); font-size:15px; font-weight:600; letter-spacing:.3px; color:var(--ivory);}
.sb-time{padding-left:4px;}
.sb-right{display:flex; align-items:center; gap:6px; padding-right:2px;}

/* ---------- 顶部 ---------- */
.topbar{display:flex; align-items:center; justify-content:space-between; height:48px; margin-top:2px;}
.brand{display:flex; align-items:center; gap:9px;}
.screw{width:9px; height:9px; border-radius:50%; position:relative; flex:none;
  background:radial-gradient(circle at 35% 30%, #ecd9b8, #a2855a 45%, #4c3a21 100%);
  box-shadow: inset 0 0 0 1px rgba(0,0,0,.45), 0 1px 0 rgba(255,255,255,.15);}
.screw::after{content:""; position:absolute; left:1.5px; right:1.5px; top:calc(50% - .5px); height:1px; background:rgba(35,24,10,.75); transform:rotate(-28deg);}
.brand-cn{font-size:19px; font-weight:700; letter-spacing:4px; color:var(--ivory); line-height:1;}
.brand-en{font-family:var(--font-tech); font-size:9.5px; letter-spacing:3.2px; color:var(--brass); margin-top:3px; line-height:1;}
.model{font-family:var(--font-tech); font-size:8.5px; letter-spacing:1.6px; color:var(--brass-hi); border:1px solid rgba(198,154,93,.55); padding:2px 5px 1px; border-radius:3px; background:rgba(0,0,0,.18); line-height:1.2; margin-left:2px;}
.icon-btn{width:40px; height:40px; border-radius:50%; border:1px solid var(--line); display:flex; align-items:center; justify-content:center; color:var(--ivory);
  background:linear-gradient(160deg, rgba(250,243,226,.15), rgba(250,243,226,.04) 45%, rgba(0,0,0,.16));
  box-shadow: inset 0 1px 0 rgba(255,255,255,.30), inset 0 -6px 10px rgba(0,0,0,.28), 0 6px 14px rgba(0,0,0,.30);
  -webkit-backdrop-filter: blur(8px); backdrop-filter: blur(8px);}

/* ---------- 扬声器格栅 ---------- */
.grille{position:relative; height:152px; margin-top:6px; border-radius:28px; padding:6px;
  background: linear-gradient(150deg, #8f7e64 0%, #4c4639 22%, #2c2a24 48%, #5b5446 78%, #3c382f 100%);
  box-shadow: 0 12px 24px rgba(0,0,0,.45), inset 0 1px 0 rgba(255,255,255,.30), inset 0 -2px 3px rgba(0,0,0,.55);}
.grille::before{content:""; position:absolute; inset:0; border-radius:28px; pointer-events:none;
  background: repeating-linear-gradient(115deg, rgba(255,255,255,.05) 0 1px, transparent 1px 3px); opacity:.75;}
.grille-inner{position:relative; height:100%; border-radius:22px; overflow:hidden; background:#1a211c;
  border:1px solid rgba(0,0,0,.58);
  box-shadow: inset 0 3px 8px rgba(0,0,0,.78), inset 0 -2px 4px rgba(255,255,255,.06);}
.mesh{position:absolute; inset:0; background-color:#222a24;
  background-image:
    radial-gradient(circle at 4px 4px, rgba(5,8,6,.94) 2.05px, transparent 2.45px),
    radial-gradient(circle at 4px 4px, rgba(255,255,255,.075) 2.45px, transparent 2.9px);
  background-size:9px 9px;
  box-shadow: inset 0 0 34px rgba(0,0,0,.85), inset 0 14px 22px rgba(0,0,0,.55);}
.mesh::after{content:""; position:absolute; inset:0;
  background: linear-gradient(180deg, rgba(255,255,255,.11), transparent 28%, rgba(0,0,0,.38) 100%);}
.tx{position:absolute; top:12px; right:13px; display:flex; align-items:center; gap:5px; padding:3px 7px 2px; border-radius:4px; background:rgba(8,11,9,.74); border:1px solid rgba(255,255,255,.10); font-family:var(--font-tech); font-size:8px; letter-spacing:1.6px; color:var(--muted); line-height:1.2;}
.tx .led{width:6px; height:6px; border-radius:50%; background:#3a1d1a; box-shadow: inset 0 0 0 1px rgba(0,0,0,.5);}
.state-recording .tx{color:var(--ivory);}
.state-recording .tx .led{background:var(--red); box-shadow: 0 0 8px rgba(255,93,80,.85), inset 0 1px 0 rgba(255,255,255,.4);}
.grille-brand{position:absolute; left:50%; bottom:11px; transform:translateX(-50%); display:flex; align-items:center; gap:7px; padding:5px 12px 4px; border-radius:6px;
  background: linear-gradient(180deg,#dab98a,#ab8652 55%,#8d6c40);
  box-shadow: 0 2px 4px rgba(0,0,0,.55), inset 0 1px 0 rgba(255,255,255,.5), inset 0 -1px 0 rgba(0,0,0,.35);}
.grille-brand span{font-family:var(--font-tech); font-size:9px; letter-spacing:2.6px; font-weight:600; color:#2c2113; line-height:1.2;}
.grille-brand i{width:3px; height:3px; border-radius:50%; background:rgba(44,33,19,.6); box-shadow: 0 0 0 .5px rgba(255,255,255,.25);}
.rivet{position:absolute; width:4px; height:4px; border-radius:50%; background: radial-gradient(circle at 35% 30%, #f0ddbd, #9a7d52 55%, #4a3820 100%); box-shadow: 0 0 0 .5px rgba(0,0,0,.5);}
.rivet.tl{left:10px; top:1px;} .rivet.tr{right:10px; top:1px;} .rivet.bl{left:10px; bottom:1px;} .rivet.br{right:10px; bottom:1px;}

/* ---------- 状态条 ---------- */
.statusline{display:flex; align-items:center; justify-content:space-between; margin-top:14px; height:22px;}
.conn{display:flex; align-items:center; gap:7px; font-size:12px; letter-spacing:.3px; color:var(--ivory-soft);}
.conn .led{width:7px; height:7px; border-radius:50%; background:var(--green); box-shadow: 0 0 8px rgba(99,213,154,.6), inset 0 1px 0 rgba(255,255,255,.5); flex:none;}
.conn .led.off{background:#3b4a41; box-shadow: inset 0 0 0 1px rgba(0,0,0,.5);}
.status-right{display:flex; align-items:center; gap:10px;}
.ch{font-family:var(--font-tech); font-size:10px; letter-spacing:2px; color:var(--brass-hi); border:1px solid rgba(198,154,93,.42); border-radius:3px; padding:2px 6px 1px; background:rgba(0,0,0,.2); line-height:1.3;}
.timer{font-family:var(--font-tech); font-size:12px; letter-spacing:1.2px; color:var(--muted); width:42px; text-align:right;}
.state-recording .timer{color:var(--red);}
.pill{font-size:11px; letter-spacing:1px; padding:2px 8px 2px; border-radius:10px; border:1px solid var(--line);}
.pill-amber{color:var(--amber-hi); border-color:rgba(255,155,61,.45); background:rgba(255,155,61,.10);}
.pill-green{color:var(--green); border-color:rgba(99,213,154,.42); background:rgba(99,213,154,.10);}

/* ---------- 显示屏（水晶玻璃卡片） ---------- */
.display{position:relative; margin-top:14px; height:170px; border-radius:28px; padding:15px 20px 12px; overflow:hidden;
  background: linear-gradient(155deg, rgba(250,243,226,.16) 0%, rgba(250,243,226,.055) 30%, rgba(5,8,6,.20) 100%);
  border:1px solid rgba(250,243,226,.20);
  box-shadow: inset 0 1.5px 0 rgba(255,255,255,.36), inset 0 0 0 1px rgba(255,255,255,.04), inset 0 -16px 28px rgba(0,0,0,.34), 0 14px 26px rgba(0,0,0,.38);
  -webkit-backdrop-filter: blur(16px) saturate(1.06); backdrop-filter: blur(16px) saturate(1.06);}
.display::before{content:""; position:absolute; left:8%; right:8%; top:2px; height:36%; border-radius:50% / 60%; pointer-events:none;
  background: linear-gradient(180deg, rgba(255,255,255,.13), rgba(255,255,255,0));}
.display::after{content:""; position:absolute; inset:0; pointer-events:none; mix-blend-mode: soft-light;
  background: repeating-linear-gradient(0deg, rgba(255,255,255,.022) 0 1px, transparent 1px 4px);}
.display-top{display:flex; align-items:center; justify-content:space-between; font-family:var(--font-tech); font-size:9.5px; letter-spacing:2.2px; color:var(--brass-hi); position:relative; z-index:1; line-height:1.2;}
.display-top .tag{display:flex; align-items:center; gap:6px;}
.display-top .dot{width:6px; height:6px; border-radius:50%; background:var(--dim); flex:none;}
.display-top .dot-amber{background:var(--amber); box-shadow: 0 0 7px rgba(255,155,61,.55);}
.display-top .dot-green{background:var(--green); box-shadow: 0 0 7px rgba(99,213,154,.55);}
.display-meta{color:var(--muted); font-family:var(--font-cn); font-size:10.5px; letter-spacing:1px;}
.display-body{position:relative; z-index:1; height:calc(100% - 22px); display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; padding:4px 2px 0;}
.idle-main{font-size:31px; font-weight:700; letter-spacing:7px; color:var(--ivory); text-indent:7px; text-shadow: 0 1px 0 rgba(0,0,0,.35);}
.sub{font-size:11.5px; letter-spacing:1.4px; color:var(--muted); margin-top:9px;}
.state-recording .display-top .tag{color:var(--red);}
.state-recording .display-top .tag .dot{background:var(--red); box-shadow: 0 0 9px rgba(255,93,80,.75);}
.rec-main{font-size:23px; font-weight:600; letter-spacing:3px; color:var(--ivory);}
.levels{display:flex; align-items:center; gap:4px; height:24px; margin:11px 0 7px;}
.levels i{width:4px; border-radius:2px; background:linear-gradient(180deg, var(--amber-hi), var(--amber)); box-shadow: 0 0 6px rgba(255,155,61,.22); display:block;}
.preview-text{width:100%; text-align:left; font-size:20px; font-weight:600; line-height:1.58; letter-spacing:.5px; color:var(--ivory);}
.sent-main{display:flex; align-items:center; gap:8px; font-size:22px; font-weight:700; letter-spacing:2px; color:var(--ivory);}
.sent-main .ic{color:var(--green);}
.sent-sub{font-size:12.5px; line-height:1.6; letter-spacing:.4px; color:var(--muted); margin-top:8px; max-width:100%;}

/* ---------- 操作行 ---------- */
.actions{height:60px; margin-top:14px; display:flex; align-items:center; justify-content:center; gap:12px;}
.state-recording .actions, .state-sent .actions{opacity:0; pointer-events:none;}
.segmented{display:flex; padding:4px; border-radius:16px; width:236px; height:46px;
  background: linear-gradient(160deg, rgba(8,11,9,.58), rgba(8,11,9,.36));
  border:1px solid var(--line);
  box-shadow: inset 0 2px 6px rgba(0,0,0,.55), inset 0 -1px 0 rgba(255,255,255,.08), 0 8px 16px rgba(0,0,0,.25);}
.seg{flex:1; display:flex; align-items:center; justify-content:center; gap:6px; border-radius:12px; font-size:13px; letter-spacing:1px; color:var(--muted);}
.seg.active{color:var(--ink); font-weight:700;
  background: linear-gradient(165deg, #f6efdd 0%, #e4d8bf 55%, #cfc0a3 100%);
  box-shadow: inset 0 1px 0 rgba(255,255,255,.9), inset 0 -2px 3px rgba(90,68,35,.35), 0 4px 10px rgba(0,0,0,.35);}
.seg .sdot{width:6px; height:6px; border-radius:50%; background:var(--amber); box-shadow: 0 0 6px rgba(255,155,61,.5);}
.btn{height:50px; border-radius:16px; display:flex; align-items:center; justify-content:center; gap:8px; font-size:15px; font-weight:600; letter-spacing:2px; border:1px solid var(--line); padding:0; outline:none;}
.btn-ghost{width:128px; color:var(--ivory);
  background: linear-gradient(160deg, rgba(250,243,226,.12), rgba(250,243,226,.03) 50%, rgba(0,0,0,.16));
  box-shadow: inset 0 1px 0 rgba(255,255,255,.26), inset 0 -8px 12px rgba(0,0,0,.26), 0 8px 16px rgba(0,0,0,.30);
  -webkit-backdrop-filter: blur(8px); backdrop-filter: blur(8px);}
.btn-primary{flex:1; color:var(--ink); border-color:rgba(255,225,170,.62);
  background: linear-gradient(165deg, #ffd695 0%, #ffb463 45%, #ec9134 100%);
  box-shadow: inset 0 1px 0 rgba(255,255,255,.72), inset 0 -3px 4px rgba(130,72,16,.35), 0 10px 20px rgba(0,0,0,.35), 0 0 22px rgba(255,155,61,.12);}

/* ---------- PTT 区 ---------- */
.ptt-zone{position:absolute; left:0; right:0; bottom:52px; display:flex; align-items:flex-start; justify-content:center; gap:22px;}
.side{display:flex; flex-direction:column; align-items:center; gap:7px; margin-top:53px; width:56px;}
.knob{width:54px; height:54px; border-radius:50%; display:flex; align-items:center; justify-content:center; color:var(--ivory);
  border:1px solid var(--line);
  background: linear-gradient(160deg, rgba(250,243,226,.15), rgba(250,243,226,.04) 45%, rgba(0,0,0,.18));
  box-shadow: inset 0 1px 0 rgba(255,255,255,.32), inset 0 -7px 11px rgba(0,0,0,.30), 0 8px 16px rgba(0,0,0,.35);
  -webkit-backdrop-filter: blur(10px); backdrop-filter: blur(10px);}
.side-label{font-size:10px; letter-spacing:2px; color:var(--muted);}
.ptt-wrap{display:flex; flex-direction:column; align-items:center;}
.ptt{position:relative; width:184px; height:184px; border-radius:50%; padding:6px;
  background: conic-gradient(from 210deg, #6d5332, #d9b37a 16%, #86653c 32%, #efcf9d 48%, #7d5d36 64%, #c9a267 81%, #6d5332 100%);
  box-shadow: 0 18px 34px rgba(0,0,0,.55), inset 0 2px 1px rgba(255,255,255,.30), inset 0 -4px 7px rgba(0,0,0,.55);}
.ptt::before{content:""; position:absolute; inset:0; border-radius:50%; pointer-events:none; opacity:.55;
  background: repeating-conic-gradient(rgba(255,255,255,.10) 0deg 1deg, transparent 1deg 2.6deg);}
.ptt::after{content:""; position:absolute; inset:-4px; border-radius:50%; pointer-events:none;
  box-shadow: 0 0 0 1px rgba(255,240,214,.14), inset 0 0 0 1px rgba(0,0,0,.40);}
.ptt-glass{position:relative; z-index:1; width:100%; height:100%; border-radius:50%; overflow:hidden; display:flex; flex-direction:column; align-items:center; justify-content:center;
  border:1px solid rgba(60,45,25,.38);
  background:
    radial-gradient(120% 80% at 30% 18%, rgba(255,255,255,.78), rgba(255,255,255,.12) 30%, transparent 52%),
    linear-gradient(160deg, #f5eedc 0%, #e5d9c0 44%, #cdbfa2 78%, #b8a88a 100%);
  box-shadow: inset 0 2px 1px rgba(255,255,255,.92), inset 0 -10px 18px rgba(84,62,32,.40), inset 0 0 0 1px rgba(255,255,255,.35), 0 6px 12px rgba(0,0,0,.28);}
.ptt-glass::before{content:""; position:absolute; top:5%; left:13%; right:13%; height:36%; border-radius:50%; pointer-events:none;
  background: linear-gradient(180deg, rgba(255,255,255,.68), rgba(255,255,255,0)); filter: blur(2px);}
.ptt-glass::after{content:""; position:absolute; left:16%; right:16%; bottom:6%; height:18%; border-radius:50%; pointer-events:none;
  background: linear-gradient(0deg, rgba(255,255,255,.28), rgba(255,255,255,0)); filter: blur(1px);}
.ptt-label{position:relative; z-index:2; font-size:21px; font-weight:700; letter-spacing:2.5px; color:#2f2415; text-indent:2.5px; text-shadow: 0 1px 0 rgba(255,255,255,.45);}
.ptt-sub{position:relative; z-index:2; font-family:var(--font-tech); font-size:10px; letter-spacing:4.5px; color:rgba(47,36,21,.58); margin-top:4px; text-indent:4.5px;}
.ptt-caption{margin-top:13px; font-size:11px; letter-spacing:1.4px; color:var(--muted); height:16px; white-space:nowrap;}
.state-recording .ptt{transform: translateY(3px) scale(.982); padding:7px;
  box-shadow: 0 10px 20px rgba(0,0,0,.55), inset 0 2px 1px rgba(255,255,255,.25), 0 0 34px rgba(255,155,61,.18);}
.state-recording .ptt-glass{background:
    radial-gradient(120% 80% at 30% 18%, rgba(255,240,210,.8), rgba(255,255,255,.10) 30%, transparent 52%),
    linear-gradient(160deg, #ffd28a 0%, #f3b058 48%, #db8b35 82%, #c97a28 100%);
  box-shadow: inset 0 2px 1px rgba(255,255,255,.85), inset 0 -12px 20px rgba(112,62,12,.45), inset 0 0 0 1px rgba(255,255,255,.30);}
.home{position:absolute; left:50%; bottom:9px; width:134px; height:5px; margin-left:-67px; border-radius:3px; background:rgba(240,232,212,.36); z-index:5;}

/* ---------- 设置页 ---------- */
.nav{display:flex; align-items:center; justify-content:space-between; height:46px; margin-top:2px;}
.nav .back{display:flex; align-items:center; gap:2px; height:32px; padding:0 11px 0 6px; border-radius:14px; border:1px solid var(--line); color:var(--ivory); font-size:13px; letter-spacing:.5px;
  background:linear-gradient(160deg, rgba(250,243,226,.12), rgba(0,0,0,.12));
  box-shadow: inset 0 1px 0 rgba(255,255,255,.22), 0 6px 12px rgba(0,0,0,.25);}
.nav-title{display:flex; align-items:baseline; gap:8px; font-size:18px; font-weight:700; letter-spacing:3px; color:var(--ivory);}
.nav-title span{font-family:var(--font-tech); font-weight:400; font-size:9px; letter-spacing:2.6px; color:var(--brass);}
.nav-spacer{width:66px;}
.section-label{margin:13px 4px 6px; display:flex; align-items:center; gap:8px; font-family:var(--font-tech); font-size:9.5px; letter-spacing:2.4px; color:var(--brass);}
.section-label::after{content:""; flex:1; height:1px; background:linear-gradient(90deg, rgba(198,154,93,.35), transparent);}
.card{border-radius:22px; overflow:hidden; border:1px solid rgba(250,243,226,.17);
  background: linear-gradient(160deg, rgba(250,243,226,.10), rgba(250,243,226,.035) 45%, rgba(5,8,6,.18));
  box-shadow: inset 0 1px 0 rgba(255,255,255,.22), inset 0 -10px 18px rgba(0,0,0,.22), 0 10px 22px rgba(0,0,0,.28);
  -webkit-backdrop-filter: blur(14px); backdrop-filter: blur(14px);}
.row{display:flex; align-items:center; justify-content:space-between; min-height:44px; padding:0 15px; font-size:13.5px; color:var(--ivory);}
.row + .row{border-top:1px solid rgba(247,239,219,.085);}
.row-label{letter-spacing:.4px;}
.row-right{display:flex; align-items:center; gap:5px; color:var(--muted); font-size:12.5px;}
.row-right .val{letter-spacing:.3px;}
.row-right .tech{font-family:var(--font-tech); letter-spacing:.8px;}
.row-right .ic{color:var(--dim);}
.dev-row{min-height:64px; gap:11px; justify-content:flex-start;}
.dev-icon{width:38px; height:38px; border-radius:12px; display:flex; align-items:center; justify-content:center; color:var(--ivory); flex:none;
  background: linear-gradient(160deg, rgba(250,243,226,.16), rgba(0,0,0,.18)); border:1px solid var(--line);
  box-shadow: inset 0 1px 0 rgba(255,255,255,.25), 0 4px 8px rgba(0,0,0,.25);}
.dev-text{flex:1; min-width:0;}
.dev-name{font-size:14px; font-weight:600; letter-spacing:.6px; color:var(--ivory);}
.dev-sub{font-family:var(--font-tech); font-size:10.5px; letter-spacing:1px; color:var(--muted); margin-top:3px;}
.dev-status{display:flex; align-items:center; gap:5px; font-size:11.5px; color:var(--green); letter-spacing:.5px; flex:none;}
.dev-status .led{width:7px; height:7px; border-radius:50%; background:var(--green); box-shadow: 0 0 8px rgba(99,213,154,.6);}
.link-row{color:var(--brass-hi);}
.link-row .row-label{color:var(--brass-hi);}
.link-row .ic{color:var(--brass-hi);}
.switch{width:46px; height:28px; border-radius:14px; position:relative; flex:none;
  background: linear-gradient(165deg, #ffcf8a, #f09b42 55%, #d97f28); border:1px solid rgba(255,224,170,.6);
  box-shadow: inset 0 1px 0 rgba(255,255,255,.55), inset 0 -3px 5px rgba(110,58,10,.35);}
.switch::after{content:""; position:absolute; top:2px; right:2px; width:22px; height:22px; border-radius:50%;
  background: radial-gradient(circle at 35% 25%, #fffdf5, #efe6d1 55%, #cfc2a8); box-shadow: 0 2px 4px rgba(0,0,0,.35);}
.switch.off{background: linear-gradient(165deg, rgba(8,11,9,.6), rgba(8,11,9,.4)); border-color:var(--line); box-shadow: inset 0 2px 5px rgba(0,0,0,.5);}
.switch.off::after{right:auto; left:2px; background: radial-gradient(circle at 35% 25%, #d8d2c2, #a9a290);}
.footnote{text-align:center; margin-top:15px; font-size:10px; line-height:1.8; letter-spacing:1px; color:var(--dim);}
`;
fs.writeFileSync(path.join(SCREENS, 'style.css'), css, 'utf8');

/* ------------------------------------------------------------------ */
/* 屏幕生成                                                            */
/* ------------------------------------------------------------------ */
const sb = `<div class="statusbar">
  <div class="sb-time">9:41</div>
  <div class="sb-right">
    <svg width="18" height="12" viewBox="0 0 18 12" fill="none"><rect x="0" y="7" width="3" height="5" rx=".8" fill="currentColor"/><rect x="5" y="5" width="3" height="7" rx=".8" fill="currentColor"/><rect x="10" y="2.6" width="3" height="9.4" rx=".8" fill="currentColor"/><rect x="15" y="0" width="3" height="12" rx=".8" fill="currentColor" opacity=".4"/></svg>
    <svg width="16" height="12" viewBox="0 0 16 12" fill="none"><path d="M1 4.2C5 .9 11 .9 15 4.2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><path d="M3.4 7C6 4.8 10 4.8 12.6 7" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><circle cx="8" cy="10" r="1.4" fill="currentColor"/></svg>
    <svg width="26" height="12" viewBox="0 0 26 12" fill="none"><rect x=".8" y=".8" width="21.5" height="10.4" rx="3.1" stroke="currentColor" stroke-opacity=".55" stroke-width="1.1"/><rect x="2.4" y="2.4" width="16.5" height="7.2" rx="1.8" fill="currentColor"/><path d="M24 4.2v3.6c.9-.3 1.4-1 1.4-1.8s-.5-1.5-1.4-1.8z" fill="currentColor" opacity=".55"/></svg>
  </div>
</div>`;

const grille = `<div class="grille">
  <div class="grille-inner">
    <div class="mesh"></div>
    <div class="tx"><span class="led"></span>TX</div>
    <div class="grille-brand"><i></i><span>SHUNYU</span><i></i></div>
  </div>
  <span class="rivet tl"></span><span class="rivet tr"></span><span class="rivet bl"></span><span class="rivet br"></span>
</div>`;

const pttZone = (caption, label = '按住说话', sub = 'PTT') => `<div class="ptt-zone">
  <div class="side">
    <div class="knob">${svgIcon('history', '', 21)}</div>
    <div class="side-label">记录</div>
  </div>
  <div class="ptt-wrap">
    <div class="ptt"><div class="ptt-glass"><span class="ptt-label">${label}</span><span class="ptt-sub">${sub}</span></div></div>
    <div class="ptt-caption">${caption}</div>
  </div>
  <div class="side">
    <div class="knob">${svgIcon('tune', '', 21)}</div>
    <div class="side-label">设置</div>
  </div>
</div>`;

const segmented = `<div class="segmented"><div class="seg active"><span class="sdot"></span>预览确认</div><div class="seg">直发</div></div>`;

function page(state, title, rightSlot, displayHtml, actionsHtml, caption, pttLabel, pttSub) {
  return `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=390, initial-scale=1">
<title>瞬语 · ${title}</title>
<link rel="stylesheet" href="style.css">
</head>
<body class="state-${state}">
<div class="screen">
  ${sb}
  <div class="topbar">
    <div class="brand">
      <span class="screw"></span>
      <span class="brand-cn">瞬语</span>
      <span class="brand-en">SHUNYU</span>
      <span class="model">SY-01</span>
    </div>
    <button class="icon-btn" aria-label="设置">${svgIcon('tune', '', 20)}</button>
  </div>
  ${grille}
  <div class="statusline">
    <div class="conn"><span class="led"></span><span>已连接 · DESKTOP-7K2</span></div>
    <div class="status-right">${rightSlot}</div>
  </div>
  <div class="display">
    ${displayHtml}
  </div>
  <div class="actions">${actionsHtml || segmented}</div>
  ${pttZone(caption, pttLabel, pttSub)}
  <div class="home"></div>
</div>
</body>
</html>
`;
}

/* 01 待机 */
const idle = page(
  'idle', '待机',
  `<span class="ch">CH 01</span><span class="timer">00:00</span>`,
  `<div class="display-top"><span class="tag"><span class="dot dot-amber"></span>READY</span><span class="display-meta">轻整理 · 中文</span></div>
   <div class="display-body">
     <div class="idle-main">待命中</div>
     <div class="sub">按住下方按键说话 · 松手上滑取消</div>
   </div>`,
  segmented,
  `松手上滑取消 · 默认预览确认`
);

/* 02 录音中 */
const bars = [28, 55, 82, 42, 92, 60, 34, 74, 48, 88, 52, 30].map(h => `<i style="height:${h}%"></i>`).join('');
const recording = page(
  'recording', '录音中',
  `<span class="ch">TX</span><span class="timer">00:03</span>`,
  `<div class="display-top"><span class="tag"><span class="dot"></span>REC</span><span class="display-meta">轻整理 · 中文</span></div>
   <div class="display-body">
     <div class="rec-main">正在聆听…</div>
     <div class="levels">${bars}</div>
     <div class="sub">松手结束 · 上滑取消</div>
   </div>`,
  segmented,
  `松手结束 · 上滑取消`,
  '松开结束',
  'RELEASE'
);

/* 03 预览确认 */
const preview = page(
  'preview', '预览确认',
  `<span class="ch">CH 01</span><span class="pill pill-amber">待确认</span>`,
  `<div class="display-top"><span class="tag"><span class="dot dot-amber"></span>PREVIEW</span><span class="display-meta">轻整理 · 16 字</span></div>
   <div class="display-body">
     <div class="preview-text">我觉得这个方案可以，明天再确认一下。</div>
   </div>`,
  `<button class="btn btn-ghost">${svgIcon('retry', '', 18)}重说</button><button class="btn btn-primary">${svgIcon('send', '', 18)}发送</button>`,
  `按住重新说话`
);

/* 04 已发送 */
const sent = page(
  'sent', '已发送',
  `<span class="ch">CH 01</span><span class="pill pill-green">已上屏</span>`,
  `<div class="display-top"><span class="tag"><span class="dot dot-green"></span>SENT</span><span class="display-meta">轻整理 · 16 字</span></div>
   <div class="display-body">
     <div class="sent-main">${svgIcon('check', '', 22)}<span>已发送到电脑</span></div>
     <div class="sent-sub">我觉得这个方案可以，明天再确认一下。</div>
   </div>`,
  segmented,
  `已输入到当前光标`
);

/* 05 设置页 */
const settings = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=390, initial-scale=1">
<title>瞬语 · 设置</title>
<link rel="stylesheet" href="style.css">
</head>
<body class="state-settings">
<div class="screen">
  ${sb}
  <div class="nav">
    <div class="back">${svgIcon('back', '', 18)}返回</div>
    <div class="nav-title">设置<span>SETTINGS</span></div>
    <div class="nav-spacer"></div>
  </div>

  <div class="section-label">已连接电脑</div>
  <div class="card">
    <div class="row dev-row">
      <div class="dev-icon">${svgIcon('monitor', '', 20)}</div>
      <div class="dev-text">
        <div class="dev-name">DESKTOP-7K2</div>
        <div class="dev-sub">192.168.1.201 : 17890</div>
      </div>
      <div class="dev-status"><span class="led"></span>在线</div>
    </div>
    <div class="row link-row"><span class="row-label">重新扫码配对</span><div class="row-right">${svgIcon('scan', '', 17)}${svgIcon('chevron', '', 16)}</div></div>
    <div class="row link-row"><span class="row-label">移除配对</span><div class="row-right">${svgIcon('close', '', 16)}</div></div>
  </div>

  <div class="section-label">输入</div>
  <div class="card">
    <div class="row"><span class="row-label">发送模式</span><div class="row-right"><span class="val">预览确认</span>${svgIcon('chevron', '', 16)}</div></div>
    <div class="row"><span class="row-label">整理强度</span><div class="row-right"><span class="val">轻整理</span>${svgIcon('chevron', '', 16)}</div></div>
    <div class="row"><span class="row-label">语言</span><div class="row-right"><span class="val">中文普通话</span></div></div>
    <div class="row"><span class="row-label">语音口令</span><div class="row-right"><span class="val">换行 / 新段落</span>${svgIcon('chevron', '', 16)}</div></div>
  </div>

  <div class="section-label">体验</div>
  <div class="card">
    <div class="row"><span class="row-label">保持屏幕常亮</span><span class="switch"></span></div>
    <div class="row"><span class="row-label">声音与触觉</span><div class="row-right"><span class="val">触觉 + 提示音</span>${svgIcon('chevron', '', 16)}</div></div>
    <div class="row"><span class="row-label">保留历史记录</span><div class="row-right"><span class="val">20 条</span>${svgIcon('chevron', '', 16)}</div></div>
  </div>

  <div class="section-label">关于</div>
  <div class="card">
    <div class="row"><span class="row-label">版本</span><div class="row-right"><span class="val tech">0.1.0 · 体验版</span></div></div>
    <div class="row"><span class="row-label">型号</span><div class="row-right"><span class="val tech">SHUNYU SY-01</span></div></div>
  </div>

  <div class="footnote">局域网离线识别 · 音频不出本机网络<br>SHUNYU · 2026</div>
  <div class="home"></div>
</div>
</body>
</html>
`;

fs.writeFileSync(path.join(SCREENS, '01-idle.html'), idle, 'utf8');
fs.writeFileSync(path.join(SCREENS, '02-recording.html'), recording, 'utf8');
fs.writeFileSync(path.join(SCREENS, '03-preview.html'), preview, 'utf8');
fs.writeFileSync(path.join(SCREENS, '04-sent.html'), sent, 'utf8');
fs.writeFileSync(path.join(SCREENS, '05-settings.html'), settings, 'utf8');

/* ------------------------------------------------------------------ */
/* Mockup 总览页                                                       */
/* ------------------------------------------------------------------ */
const screensMeta = [
  ['01-idle.html', '01', '待机 · 已连接', 'READY / 预览确认模式；PTT 水晶按键 + 黄铜包边 + 金属格栅。'],
  ['02-recording.html', '02', '按住说话', 'TX 红灯亮起、电平条跳动；PTT 下压变为琥珀色；提示上滑取消。'],
  ['03-preview.html', '03', '预览确认（默认）', '松手上传后展示整理结果；“重说 / 发送”双键，确认后才上屏。'],
  ['04-sent.html', '04', '已发送', 'SENT 绿灯与勾选确认；文字已进入电脑当前光标。'],
  ['05-settings.html', '05', '设置', 'iOS 16 分组玻璃卡片 + 复古刻字；配对、模式、整理、常亮、历史。'],
];

const phoneFrame = ([file, num, title, desc]) => `
  <div class="phone-col">
    <div class="phone"><div class="phone-inner"><iframe src="screens/${file}" width="390" height="844" scrolling="no" frameborder="0"></iframe></div></div>
    <div class="phone-cap"><span class="num">${num}</span><div><div class="cap-title">${title}</div><div class="cap-desc">${desc}</div></div></div>
  </div>`;

const swatches = [
  ['#0f1512', '炭黑', 'Carbon'],
  ['#1d2922', '松墨绿', 'Pine'],
  ['#f0e8d4', '象牙白', 'Ivory'],
  ['#c69a5d', '黄铜', 'Brass'],
  ['#ff9b3d', '琥珀', 'Amber'],
  ['#63d59a', '信号绿', 'LED Green'],
  ['#ff5d50', '发射红', 'TX Red'],
];

const mockup = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>瞬语 · 复古对讲机 UI 初版（iOS 16 水晶风格）</title>
<style>
  :root{--ivory:#f0e8d4;--muted:#a9a18d;--dim:#7d7869;--brass:#c69a5d;--brass-hi:#f1d5a2;--amber:#ff9b3d;--line:rgba(247,239,219,.14);}
  *{box-sizing:border-box;}
  html,body{margin:0;padding:0;background:#0b0f0d;color:var(--ivory);font-family:"PingFang SC","Microsoft YaHei UI","Microsoft YaHei",sans-serif;}
  body{background:
    radial-gradient(1200px 600px at 18% -10%, rgba(255,210,140,.06), transparent 60%),
    radial-gradient(900px 500px at 90% 0%, rgba(99,213,154,.035), transparent 55%),
    #0b0f0d;}
  .wrap{max-width:1780px;margin:0 auto;padding:46px 40px 70px;}
  .kicker{font-family:"Bahnschrift","Consolas",monospace;font-size:12px;letter-spacing:5px;color:var(--brass);}
  h1{font-size:40px;font-weight:700;letter-spacing:8px;margin:14px 0 8px;line-height:1.1;}
  h1 small{font-family:"Bahnschrift","Consolas",monospace;font-size:14px;font-weight:400;letter-spacing:4px;color:var(--brass-hi);margin-left:14px;}
  .lead{font-size:14px;line-height:1.9;color:var(--muted);letter-spacing:.6px;max-width:980px;margin:0 0 6px;}
  .meta{font-family:"Bahnschrift","Consolas",monospace;font-size:11px;letter-spacing:2px;color:var(--dim);margin-top:10px;}
  .rule{height:1px;background:linear-gradient(90deg, rgba(198,154,93,.55), rgba(198,154,93,.08) 55%, transparent);margin:22px 0 6px;}

  .phones{display:grid;grid-template-columns:repeat(5, 1fr);gap:26px;margin-top:30px;align-items:start;}
  .phone-col{min-width:0;}
  .phone{width:100%;max-width:318px;margin:0 auto;padding:11px;border-radius:46px;
    background: linear-gradient(150deg,#3a3227,#14110d 30%,#0b0907 70%,#2e271d);
    box-shadow: 0 30px 60px rgba(0,0,0,.55), inset 0 1px 0 rgba(255,255,255,.18), inset 0 0 0 1px rgba(0,0,0,.6);}
  .phone-inner{width:296px;height:640px;border-radius:36px;overflow:hidden;position:relative;background:#000;margin:0 auto;}
  .phone-inner iframe{width:390px;height:844px;border:0;transform:scale(.759);transform-origin:top left;display:block;}
  .phone-cap{display:flex;gap:10px;margin:16px 4px 0;align-items:flex-start;}
  .phone-cap .num{font-family:"Bahnschrift","Consolas",monospace;font-size:12px;letter-spacing:2px;color:var(--brass);border:1px solid rgba(198,154,93,.45);border-radius:4px;padding:3px 6px;margin-top:2px;flex:none;}
  .cap-title{font-size:14px;font-weight:700;letter-spacing:1.6px;color:var(--ivory);}
  .cap-desc{font-size:11.5px;line-height:1.75;color:var(--muted);margin-top:3px;letter-spacing:.3px;}

  .grid2{display:grid;grid-template-columns:1.05fr 1fr;gap:26px;margin-top:54px;}
  .panel{border:1px solid var(--line);border-radius:22px;padding:24px 26px;background:linear-gradient(160deg, rgba(250,243,226,.055), rgba(250,243,226,.015) 45%, rgba(0,0,0,.18));box-shadow:inset 0 1px 0 rgba(255,255,255,.10);}
  .panel h2{font-size:17px;font-weight:700;letter-spacing:3px;margin:0 0 14px;color:var(--ivory);}
  .panel h2 small{font-family:"Bahnschrift","Consolas",monospace;font-weight:400;font-size:10px;letter-spacing:2.6px;color:var(--brass);margin-left:8px;}
  .panel p, .panel li{font-size:12.5px;line-height:1.95;color:var(--muted);letter-spacing:.3px;}
  .panel ul{margin:0;padding-left:18px;}
  .panel b{color:var(--ivory);font-weight:600;}
  .tokens{display:grid;grid-template-columns:repeat(4, 1fr);gap:14px;}
  .sw{border-radius:14px;overflow:hidden;border:1px solid var(--line);}
  .sw .chip{height:62px;}
  .sw .nm{padding:8px 10px 9px;background:rgba(0,0,0,.25);}
  .sw .nm .cn{font-size:12px;font-weight:600;letter-spacing:1px;color:var(--ivory);}
  .sw .nm .en{font-family:"Bahnschrift","Consolas",monospace;font-size:9.5px;letter-spacing:1.4px;color:var(--dim);margin-top:2px;}
  .typo-row{display:flex;align-items:baseline;gap:14px;padding:9px 0;border-bottom:1px dashed rgba(247,239,219,.10);}
  .typo-row:last-child{border-bottom:0;}
  .typo-tag{font-family:"Bahnschrift","Consolas",monospace;font-size:9.5px;letter-spacing:1.8px;color:var(--brass);width:130px;flex:none;}
  .t-cn-big{font-size:25px;font-weight:700;letter-spacing:6px;}
  .t-cn-mid{font-size:16px;font-weight:600;letter-spacing:2px;}
  .t-cn-body{font-size:13px;letter-spacing:.5px;color:var(--ivory);}
  .t-tech{font-family:"Bahnschrift","Consolas",monospace;font-size:12px;letter-spacing:3px;color:var(--brass-hi);}
  .t-muted{font-size:12px;color:var(--muted);}
  .assets{display:flex;flex-wrap:wrap;gap:16px;align-items:flex-start;}
  .asset{border:1px solid var(--line);border-radius:16px;padding:12px;background:rgba(0,0,0,.22);}
  .asset img{display:block;border-radius:8px;}
  .asset .cap{font-family:"Bahnschrift","Consolas",monospace;font-size:9.5px;letter-spacing:1.5px;color:var(--dim);margin-top:8px;text-align:center;}
  .iconshelf{display:flex;flex-wrap:wrap;gap:8px;margin-top:6px;}
  .iconshelf .ic-box{width:40px;height:40px;border-radius:12px;border:1px solid var(--line);display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.22);}
  .iconshelf .ic-box img{width:20px;height:20px;}
  .notes li{margin-bottom:4px;}
  .footer{margin-top:46px;display:flex;justify-content:space-between;font-family:"Bahnschrift","Consolas",monospace;font-size:10px;letter-spacing:2px;color:var(--dim);border-top:1px solid rgba(247,239,219,.08);padding-top:16px;}
  @media (max-width:1500px){ .phones{grid-template-columns:repeat(3, 1fr);} .grid2{grid-template-columns:1fr;} }
</style>
</head>
<body>
<div class="wrap">
  <div class="kicker">SHUNYU · UI CONCEPT 01</div>
  <h1>瞬语 · 复古对讲机界面<small>IOS 16 CRYSTAL / RETRO WALKIE-TALKIE</small></h1>
  <p class="lead">把 iPhone 变成 Windows 电脑的对讲机式语音输入器。视觉上取 80/90 年代手持对讲机的机身语言——烤漆与拉丝金属、黄铜铭牌、扬声器格栅、琥珀 LED、旋钮与螺钉；材质层采用 iOS 16 的水晶玻璃：半透明磨砂卡片、顶部高光、内阴影与柔和圆角。克制配色、手作细节，避开霓虹渐变与“AI 模板感”。</p>
  <div class="meta">390 × 844 @2x · 原生 iOS App（SwiftUI）· 2026-12-31 · v0.1</div>
  <div class="rule"></div>

  <div class="phones">
    ${screensMeta.map(phoneFrame).join('')}
  </div>

  <div class="grid2">
    <div class="panel">
      <h2>色彩 <small>COLOR TOKENS</small></h2>
      <div class="tokens" style="grid-template-columns:repeat(4,1fr);">
        ${swatches.map(([hex, cn, en]) => `<div class="sw"><div class="chip" style="background:${hex}"></div><div class="nm"><div class="cn">${cn}</div><div class="en">${hex.toUpperCase()} · ${en}</div></div></div>`).join('')}
      </div>
      <h2 style="margin-top:26px;">字体与刻字 <small>TYPOGRAPHY</small></h2>
      <div class="typo-row"><div class="typo-tag">中文标题 · 700</div><div class="t-cn-big">瞬语</div></div>
      <div class="typo-row"><div class="typo-tag">界面标题 · 600</div><div class="t-cn-mid">按住说话</div></div>
      <div class="typo-row"><div class="typo-tag">正文 · 400</div><div class="t-cn-body">我觉得这个方案可以，明天再确认一下。</div></div>
      <div class="typo-row"><div class="typo-tag">工业刻字 · Bahnschrift</div><div class="t-tech">SHUNYU · SY-01 · PTT · CH 01</div></div>
      <div class="typo-row"><div class="typo-tag">辅助说明</div><div class="t-muted">松手上滑取消 · 默认预览确认</div></div>
    </div>

    <div class="panel">
      <h2>材质与组件 <small>MATERIALS &amp; PARTS</small></h2>
      <div class="assets">
        <div class="asset"><img src="assets/app-icon.svg" width="112" height="112" style="border-radius:26px;"><div class="cap">APP ICON · 1024</div></div>
        <div class="asset"><img src="assets/bg-metal.svg" width="84" height="182"><div class="cap">BG · BRUSHED METAL</div></div>
        <div class="asset" style="display:flex;flex-direction:column;align-items:center;gap:0;background:linear-gradient(160deg,#1b2620,#101612);">
          <img src="assets/ptt-idle.png" width="132" height="132"><div class="cap" style="margin-top:2px;">PTT · IDLE</div>
        </div>
        <div class="asset" style="display:flex;flex-direction:column;align-items:center;gap:0;background:linear-gradient(160deg,#1b2620,#101612);">
          <img src="assets/ptt-pressed.png" width="132" height="132"><div class="cap" style="margin-top:2px;">PTT · PRESSED</div>
        </div>
      </div>
      <div class="iconshelf">
        ${Object.keys(ICONS).map(n => `<div class="ic-box"><img src="assets/icons/${n}.svg" alt="${n}"></div>`).join('')}
      </div>
      <p style="margin:12px 0 0;font-size:11px;">图标：24 网格线性手绘 · 无 emoji / 无渐变描边 · 铜色与象牙白两套描边可换</p>
    </div>
  </div>

  <div class="grid2" style="margin-top:26px;">
    <div class="panel">
      <h2>复古 × 水晶：怎么结合 <small>DESIGN RULES</small></h2>
      <ul class="notes">
        <li><b>复古在“结构与材质”：</b>扬声器格栅、黄铜包边与铭牌、螺钉、型号刻字 SY-01、TX 指示灯、机械 PTT 键、CH 01 频道标。</li>
        <li><b>水晶在“卡片与按键表层”：</b>磨砂玻璃显示屏、顶部弧形高光、内阴影、圆角 22–28px、半透明叠加金属背景。</li>
        <li><b>配色只做四组：</b>炭黑/松墨绿（底）、象牙白（文字与 PTT）、黄铜（刻字与包边）、琥珀（唯一强调色）；红/绿只用于状态。</li>
        <li><b>信息层级：</b>显示屏 > PTT > 状态条 > 品牌刻字；中文界面，英文仅作工业刻字点缀（PTT / READY / TX / CH 01）。</li>
      </ul>
    </div>
    <div class="panel">
      <h2>刻意避开 <small>ANTI AI-SLOP CHECKLIST</small></h2>
      <ul class="notes">
        <li>不用蓝紫渐变、霓虹光晕、星光/粒子、emoji 图标、聊天气泡与机器人形象。</li>
        <li>不用“玻璃拟态 + 大色块”的通用模板；玻璃只在显示屏与按键，范围克制。</li>
        <li>不堆砌圆角胶囊；关键按钮只用黄铜/水晶两套材质，形状区分明确。</li>
        <li>不使用发光文字；所有光源来自 LED 与琥珀状态的少量点缀。</li>
        <li>后续主题：可替换为“军绿/卡其（野战电台）”“旧米白+木纹（家用 CB 机）”“铜黑（发烧对讲）”，组件结构不变。</li>
      </ul>
    </div>
  </div>

  <div class="footer">
    <span>SHUNYU · RETRO WALKIE-TALKIE UI · CONCEPT 01</span>
    <span>MOCKUP ONLY · 2026-12-31</span>
  </div>
</div>
</body>
</html>
`;
fs.writeFileSync(path.join(__dirname, 'mockup.html'), mockup, 'utf8');

/* PTT 导出页（透明底，用于截图 PNG 素材） */
const pttExport = (pressed) => `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;padding:0;width:260px;height:260px;background:transparent;display:flex;align-items:center;justify-content:center;}
.ptt{position:relative;width:184px;height:184px;border-radius:50%;padding:${pressed ? '7px' : '6px'};
  background: conic-gradient(from 210deg, #6d5332, #d9b37a 16%, #86653c 32%, #efcf9d 48%, #7d5d36 64%, #c9a267 81%, #6d5332 100%);
  box-shadow: 0 18px 34px rgba(0,0,0,.55), inset 0 2px 1px rgba(255,255,255,.30), inset 0 -4px 7px rgba(0,0,0,.55);
  transform:${pressed ? 'translateY(3px) scale(.982)' : 'none'};}
.ptt::before{content:"";position:absolute;inset:0;border-radius:50%;pointer-events:none;opacity:.55;background:repeating-conic-gradient(rgba(255,255,255,.10) 0deg 1deg, transparent 1deg 2.6deg);}
.ptt::after{content:"";position:absolute;inset:-4px;border-radius:50%;pointer-events:none;box-shadow:0 0 0 1px rgba(255,240,214,.14), inset 0 0 0 1px rgba(0,0,0,.40);}
.ptt-glass{position:relative;z-index:1;width:100%;height:100%;border-radius:50%;overflow:hidden;display:flex;flex-direction:column;align-items:center;justify-content:center;
  border:1px solid rgba(60,45,25,.38);
  background:${pressed
    ? 'radial-gradient(120% 80% at 30% 18%, rgba(255,240,210,.8), rgba(255,255,255,.10) 30%, transparent 52%), linear-gradient(160deg, #ffd28a 0%, #f3b058 48%, #db8b35 82%, #c97a28 100%)'
    : 'radial-gradient(120% 80% at 30% 18%, rgba(255,255,255,.78), rgba(255,255,255,.12) 30%, transparent 52%), linear-gradient(160deg, #f5eedc 0%, #e5d9c0 44%, #cdbfa2 78%, #b8a88a 100%)'};
  box-shadow: inset 0 2px 1px rgba(255,255,255,.92), inset 0 -10px 18px rgba(84,62,32,.40), inset 0 0 0 1px rgba(255,255,255,.35), 0 6px 12px rgba(0,0,0,.28);}
.ptt-glass::before{content:"";position:absolute;top:5%;left:13%;right:13%;height:36%;border-radius:50%;pointer-events:none;background:linear-gradient(180deg, rgba(255,255,255,.68), rgba(255,255,255,0));filter:blur(2px);}
.ptt-glass::after{content:"";position:absolute;left:16%;right:16%;bottom:6%;height:18%;border-radius:50%;pointer-events:none;background:linear-gradient(0deg, rgba(255,255,255,.28), rgba(255,255,255,0));filter:blur(1px);}
.ptt-label{position:relative;z-index:2;font-family:"PingFang SC","Microsoft YaHei UI","Microsoft YaHei",sans-serif;font-size:21px;font-weight:700;letter-spacing:2.5px;color:#2f2415;text-indent:2.5px;text-shadow:0 1px 0 rgba(255,255,255,.45);}
.ptt-sub{position:relative;z-index:2;font-family:"Bahnschrift","Consolas",monospace;font-size:10px;letter-spacing:4.5px;color:rgba(47,36,21,.58);margin-top:4px;text-indent:4.5px;}
</style></head><body><div class="ptt"><div class="ptt-glass"><span class="ptt-label">按住说话</span><span class="ptt-sub">PTT</span></div></div></body></html>`;
fs.writeFileSync(path.join(__dirname, '_export-ptt-idle.html'), pttExport(false), 'utf8');
fs.writeFileSync(path.join(__dirname, '_export-ptt-pressed.html'), pttExport(true), 'utf8');

console.log('generated screens + assets');
