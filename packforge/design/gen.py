# -*- coding: utf-8 -*-
"""生成全部界面的设计预览。

产物：
  design/preview.html   一次性浏览全部界面（标签切换）
  design/_shot.html     单屏渲染（供 headless 截图，按参数切换）

所有尺寸都以 1180×820 逻辑像素为准，页面内容区 left=90 / width=1000 / top=100。
"""

import sys

# ---------------------------------------------------------------------------
# 图标
# ---------------------------------------------------------------------------

IC = {
    "play": '<svg width="11" height="12" viewBox="0 0 12 13"><path d="M2 1.6l8 4.9-8 4.9z" fill="currentColor"/></svg>',
    "plus": '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
    "trash": '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4 7h16M9 7V5h6v2M6.5 7l.8 12.2A2 2 0 009.3 21h5.4a2 2 0 002-1.8L17.5 7"/><path d="M10 11v6M14 11v6"/></svg>',
    "folder": '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M3.5 7.5a2 2 0 012-2h3.6l1.8 2h7.6a2 2 0 012 2v7.5a2 2 0 01-2 2H5.5a2 2 0 01-2-2z"/></svg>',
    "gear": '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><circle cx="12" cy="12" r="3.2"/><path d="M19.4 13.5a7.8 7.8 0 000-3l2-1.4-2-3.4-2.3 1a7.8 7.8 0 00-2.6-1.5L14 2.6h-4l-.5 2.6A7.8 7.8 0 007 6.7l-2.3-1-2 3.4 2 1.4a7.8 7.8 0 000 3l-2 1.4 2 3.4 2.3-1a7.8 7.8 0 002.6 1.5l.5 2.6h4l.5-2.6a7.8 7.8 0 002.6-1.5l2.3 1 2-3.4z"/></svg>',
    "check": '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M2 5.2l1.9 1.9L8 3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    "upload": '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 15V4.5M8.2 8.3L12 4.5l3.8 3.8"/><path d="M4.5 14.5v3a2 2 0 002 2h11a2 2 0 002-2v-3"/></svg>',
    "extract": '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.5V15M8.2 11.2L12 15l3.8-3.8"/><path d="M4.5 14.5v3a2 2 0 002 2h11a2 2 0 002-2v-3"/></svg>',
    "lock": '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><rect x="5" y="10.5" width="14" height="9.5" rx="2.2"/><path d="M8.2 10.5V8a3.8 3.8 0 017.6 0v2.5"/></svg>',
    "eye": '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M2.5 12S6 6.5 12 6.5 21.5 12 21.5 12 18 17.5 12 17.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.6"/></svg>',
    "edit": '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M15.5 4.5l4 4L8 20H4v-4z"/></svg>',
    "layers": '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M12 3.5l8.5 4.6L12 12.7 3.5 8.1z"/><path d="M4.5 12.5l7.5 4 7.5-4M4.5 16.5l7.5 4 7.5-4"/></svg>',
    "archive": '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="4.5" rx="1.2"/><path d="M5 9v9a2 2 0 002 2h10a2 2 0 002-2V9"/><path d="M10 13h4"/></svg>',
    "file": '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M6 3.5h7.5L19 9v11.5H6z"/><path d="M13.5 3.5V9H19"/></svg>',
    "warn": '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M12 4.5l8.5 15h-17z"/><path d="M12 10v4M12 16.8v.2"/></svg>',
    "x": '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M1.6 1.6l6.8 6.8M8.4 1.6l-6.8 6.8" stroke="currentColor" stroke-width="1.1"/></svg>',
    "min": '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M1 5h8" stroke="currentColor" stroke-width="1.1"/></svg>',
    "max": '<svg width="10" height="10" viewBox="0 0 10 10"><rect x="1.2" y="1.2" width="7.6" height="7.6" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
    "sun": '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="12" cy="12" r="4.2"/><path d="M12 2.6v2.4M12 19v2.4M2.6 12h2.4M19 12h2.4M5.4 5.4l1.7 1.7M16.9 16.9l1.7 1.7M18.6 5.4l-1.7 1.7M7.1 16.9l-1.7 1.7"/></svg>',
    "chev": '<svg width="9" height="9" viewBox="0 0 10 10"><path d="M2 4l3 3 3-3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>',
}

CSS = r"""
@font-face { font-family: MiSans; src: url("MiSans-Medium.ttf"); font-weight: 500; }
@font-face { font-family: MiSans; src: url("MiSans-Demibold.ttf"); font-weight: 600; }
:root {
  --bg:#0F1117; --surface:#161922; --card:#1C1F2B; --card-alt:#252836;
  --border:#2E3242; --divider:#252834;
  --text:#F1F4F8; --text2:#B8BCC8; --text3:#7D8296;
  --accent:#3B8DFF; --on-accent:#FFFFFF; --sel:#2A3C5E; --accent-dim:#1A3A6E;
  --ok:#34D77C; --warn:#FFC156; --err:#FF5C5C;
}
* { box-sizing: border-box; }
html, body { margin:0; padding:0; background:#07080B; }
body { font-family: MiSans, "Microsoft YaHei UI", sans-serif; font-weight:500; color:var(--text);
       -webkit-font-smoothing:antialiased; }
.win { position:relative; width:1180px; height:820px; overflow:hidden; background:var(--bg); color:var(--text); }

/* 标题栏 */
.titlebar { position:absolute; inset:0 0 auto 0; height:44px; }
.brand { position:absolute; left:12px; top:12px; height:20px; display:flex; align-items:center; gap:6px; }
.brand img { width:20px; height:20px; display:block; }
.brand span { font-weight:600; font-size:12.5px; color:var(--text2); letter-spacing:.1px; }
.wbtn { position:absolute; top:0; width:46px; height:44px; display:grid; place-items:center; color:var(--text3); }
.wbtn.close { right:0; } .wbtn.max { right:46px; } .wbtn.min { right:92px; }

/* 标签栏 */
.tabs { position:absolute; left:16px; top:44px; height:48px; display:flex; align-items:center; gap:4px; }
.tab { position:relative; height:48px; padding:0 12px; display:flex; align-items:center;
       font-size:13px; color:var(--text2); }
.tab.on { color:var(--text); font-weight:600; }
.tab.on::after { content:""; position:absolute; left:10px; right:10px; bottom:4px; height:2px;
                 border-radius:2px; background:var(--accent); }
.tab .chev { margin-left:5px; color:var(--text3); display:flex; }
.themebtn { position:absolute; right:16px; top:51px; width:30px; height:30px; border:1px solid var(--border);
            border-radius:10px; display:grid; place-items:center; color:var(--text2); }

/* 底栏 */
.dock { position:absolute; left:0; right:0; bottom:0; height:30px; background:var(--surface);
        border-top:1px solid var(--divider); display:flex; align-items:center; padding:0 20px; gap:8px; }
.dock .dot { width:7px; height:7px; border-radius:4px; background:var(--ok); }
.dock .st { font-size:12px; color:var(--text2); }
.dock .r { margin-left:auto; font-size:11.5px; color:var(--text3); }
.dock .bar { width:220px; height:4px; border-radius:2px; background:var(--card-alt); overflow:hidden; }
.dock .bar i { display:block; height:4px; background:var(--accent); }

/* 页面 */
.page { position:absolute; left:90px; top:100px; width:1000px; }
.h1 { position:absolute; left:0; top:0; font-size:24px; font-weight:600; letter-spacing:.2px; line-height:1.1; }
.sub { position:absolute; left:0; top:36px; font-size:12.5px; color:var(--text3); line-height:1.5; }
.primary { position:absolute; right:0; top:0; height:38px; padding:0 18px; border-radius:10px;
           background:var(--accent); color:var(--on-accent); font-weight:600; font-size:13px;
           display:flex; align-items:center; gap:8px; }
.primary.ghost { background:var(--card-alt); color:var(--text); border:1px solid var(--border); font-weight:500; }

.sec { position:absolute; left:0; width:1000px; height:16px; display:flex; align-items:center; gap:12px; }
.sec b { font-weight:500; font-size:12px; color:var(--text3); letter-spacing:.6px; white-space:nowrap; }
.sec i { flex:1; height:1px; background:var(--divider); }
.sec .tail { font-size:11.5px; color:var(--text3); }

.card { position:absolute; left:0; width:1000px; background:var(--card); border:1px solid var(--border);
        border-radius:12px; }

/* 通用元件 */
.btn { height:32px; padding:0 14px; border-radius:9px; background:var(--card-alt); border:1px solid var(--border);
       display:inline-flex; align-items:center; gap:7px; font-size:12.5px; color:var(--text); }
.btn.sm { height:26px; padding:0 10px; font-size:11.5px; border-radius:7px; }
.btn.accent { background:var(--accent); border-color:var(--accent); color:#fff; font-weight:600; }
.btn.quiet { background:transparent; border-color:transparent; color:var(--text2); }
.chip { height:20px; padding:0 8px; border-radius:6px; font-size:11px; display:inline-flex; align-items:center; gap:5px; }
.chip.ok { color:var(--ok); background:rgba(52,215,124,.12); }
.chip.warn { color:var(--warn); background:rgba(255,193,86,.12); }
.chip.mute { color:var(--text3); background:var(--card-alt); }
.chip.acc { color:var(--accent); background:rgba(59,141,255,.12); }
.kv { display:grid; grid-template-columns:96px 1fr; gap:8px 0; font-size:12.5px; }
.kv .k { color:var(--text3); }
.kv .v { color:var(--text2); }
.muted { color:var(--text3); font-size:11.5px; }
.mono { font-family:"Cascadia Mono", Consolas, monospace; }

/* 文件行 */
.frow { display:flex; align-items:center; gap:10px; height:40px; padding:0 12px; border-radius:8px; }
.frow:hover { background:rgba(255,255,255,.03); }
.frow .ic { width:28px; height:28px; border-radius:8px; background:var(--card-alt); display:grid; place-items:center; color:var(--text3); }
.frow .nm { font-size:12.5px; }
.frow .sb { font-size:11px; color:var(--text3); margin-top:2px; }
.frow .sz { width:88px; text-align:right; font-size:11.5px; color:var(--text3); white-space:nowrap; }
.frow .act { display:flex; gap:2px; color:var(--text3); }

/* 开关 / 勾选 */
.tg { display:flex; align-items:center; gap:9px; font-size:12.5px; color:var(--text2); }
.switch { width:32px; height:18px; border-radius:9px; background:var(--accent); position:relative; }
.switch .k { position:absolute; right:2px; top:2px; width:14px; height:14px; border-radius:7px; background:#fff; }
.switch.off { background:var(--card-alt); border:1px solid var(--border); }
.switch.off .k { right:auto; left:2px; background:var(--text3); }
.cb { width:16px; height:16px; border-radius:5px; border:1px solid var(--border); background:var(--card); }
.cb.on { background:var(--accent); border-color:var(--accent); display:grid; place-items:center; color:#fff; }

/* 任务窗口 */
.backdrop { position:absolute; inset:0; background:#05060A; }
.taskwin { position:absolute; left:260px; top:150px; width:660px; height:520px; border-radius:12px;
           background:var(--surface); border:1px solid var(--border); overflow:hidden;
           box-shadow:0 24px 60px rgba(0,0,0,.55); }
.tw-head { height:46px; display:flex; align-items:center; gap:8px; padding:0 8px 0 14px; border-bottom:1px solid var(--divider); }
.tw-head img { width:18px; height:18px; }
.tw-head .t { font-size:12.5px; font-weight:600; }
.tw-head .s { font-size:11.5px; color:var(--text3); }
.tw-body { padding:20px 22px 0; }
.tw-foot { position:absolute; left:0; right:0; bottom:0; height:60px; border-top:1px solid var(--divider);
           display:flex; align-items:center; padding:0 18px; gap:8px; background:var(--surface); }
.pbar { height:8px; border-radius:4px; background:var(--card-alt); overflow:hidden; }
.pbar i { display:block; height:8px; background:var(--accent); }

/* 预览卡：压缩 / 解压共用，空态与有文件态同高，6 行内部滚动 */
.pv{position:absolute;left:0;top:66px;width:1000px;border-radius:12px;background:var(--card);
    border:1px solid var(--border);overflow:hidden}
.pv .h{height:34px;display:flex;align-items:center;padding:0 10px 0 16px;border-bottom:1px solid var(--divider)}
.pv .h .n{font-size:12px;font-weight:600;color:var(--text2)}
.pv .h .a{margin-left:auto;display:flex;align-items:center;gap:2px}
.prow{display:flex;align-items:center;gap:10px;height:33px;padding:0 16px}
.prow .ic{width:22px;height:22px;border-radius:6px;background:var(--card-alt);display:grid;
          place-items:center;color:var(--text3);flex:none}
.prow .nm{font-size:11.5px;line-height:1.3}
.prow .sb{font-size:10px;color:var(--text3);line-height:1.3}
.prow .sz{width:72px;text-align:right;font-size:11px;color:var(--text3);white-space:nowrap}
.sbar{position:absolute;right:5px;top:42px;bottom:8px;width:3px;border-radius:2px;background:rgba(255,255,255,.05)}
.sbar i{position:absolute;left:0;top:0;width:3px;height:58px;border-radius:2px;background:rgba(255,255,255,.2)}

.pdrop{position:absolute;left:0;top:66px;width:1000px;height:236px;border-radius:12px;
       border:1px dashed #39405A;background:rgba(255,255,255,.014);display:flex;
       flex-direction:column;align-items:center;justify-content:center}
.pdrop .plate{width:46px;height:46px;border-radius:13px;background:var(--card);
              border:1px solid var(--border);display:grid;place-items:center;color:var(--accent);margin-bottom:12px}
.pdrop .t{font-size:13.5px;font-weight:600}
.pdrop .s{font-size:11.5px;color:var(--text3);margin-top:6px}

/* 输出格式：一整张卡 + 内部分段（与引擎页分段控件同一套语言） */
.segcard{position:absolute;left:0;width:1000px;height:52px;border-radius:12px;background:var(--card);
         border:1px solid var(--border);display:flex;overflow:hidden}
.seg{flex:1;display:flex;align-items:center;gap:10px;padding:0 16px;border-left:1px solid var(--divider)}
.seg:first-child{border-left:none}
.seg .ic{width:24px;height:24px;border-radius:7px;background:rgba(255,255,255,.05);
         display:grid;place-items:center;color:var(--text3);flex:none}
.seg .a{font-size:12.5px;font-weight:600;line-height:1.25}
.seg .b{font-size:10.5px;color:var(--text3);line-height:1.25;margin-top:2px}
.seg.on{background:var(--sel)}
.seg.on .ic{background:rgba(59,141,255,.18);color:#D3E3FF}
.seg.on .a{color:#F1F6FF}
.seg.on .b{color:#A9C6F5}

/* 压缩算法：一整张卡 + 4×2 网格，只留发丝线 */
.agrid{position:absolute;left:0;width:1000px;height:96px;border-radius:12px;background:var(--card);
       border:1px solid var(--border);display:grid;grid-template-columns:repeat(4,1fr);
       grid-template-rows:1fr 1fr;overflow:hidden}
.acell{padding:6px 14px;border-left:1px solid var(--divider);border-top:1px solid var(--divider);
       display:flex;flex-direction:column;justify-content:center}
.acell:nth-child(-n+4){border-top:none}
.acell:nth-child(4n+1){border-left:none}
.acell .t{display:flex;align-items:baseline;gap:6px}
.acell .a{font-size:12.5px;font-weight:600;line-height:1.2}
.acell .b{font-size:10px;color:var(--text3);line-height:1.2}
.acell .mrow{display:flex;gap:12px;margin-top:5px}
.acell .m{flex:1;display:flex;align-items:center;gap:5px;font-size:9px;color:var(--text3)}
.acell .m .k{flex:none}
.acell .m .track{flex:1;height:3px;border-radius:2px;background:rgba(255,255,255,.1);overflow:hidden}
.acell .m .fill{display:block;height:3px;border-radius:2px;background:rgba(158,164,182,.92)}
.acell.on{background:var(--sel)}
.acell.on .a{color:#F1F6FF}
.acell.on .m{color:#9DB8E4}
.acell.on .m .fill{background:var(--accent)}

/* 底部并排两卡 */
.cdual{position:absolute;left:0;width:1000px;display:grid;grid-template-columns:490px 490px;gap:20px}
.cpane{height:144px;border-radius:12px;background:var(--card);border:1px solid var(--border);
       padding:12px 18px;display:flex;flex-direction:column}
.cpane .ttl{font-size:11.5px;font-weight:600;color:var(--text3);letter-spacing:.5px;
            line-height:15px;margin-bottom:6px}
.cgrid{display:grid;grid-template-columns:30px 1fr 20px 46px;column-gap:10px;
       grid-auto-rows:34px;row-gap:2px;align-items:center}
.cgrid .l{font-size:12px;color:var(--text2)}
.cgrid .track{position:relative;height:4px;border-radius:2px;background:var(--card-alt)}
.cgrid .fill{position:absolute;left:0;top:0;height:4px;border-radius:2px;background:var(--accent)}
.cgrid .knob{position:absolute;top:50%;width:13px;height:13px;border-radius:7px;background:#fff;
             transform:translate(-50%,-50%);box-shadow:0 1px 4px rgba(0,0,0,.5)}
.cgrid .v{text-align:right;font-family:"Cascadia Mono",Consolas,monospace;font-size:11px;color:var(--accent)}
.cgrid .auto{height:24px;border-radius:7px;background:var(--card-alt);border:1px solid var(--border);
             font-size:11px;color:var(--text2);display:flex;align-items:center;justify-content:center}
.cgrid .seg2wrap{display:flex;align-items:center;gap:10px}
.seg2{display:flex;gap:2px;background:var(--card-alt);padding:2px;border-radius:8px}
.seg2 span{width:34px;text-align:center;padding:3px 0;font-size:11px;color:var(--text3);border-radius:6px}
.seg2 span.on{background:var(--sel);color:var(--text)}
.seg2wrap .tg{margin-left:auto}
.cpath{height:34px;border-radius:9px;background:var(--card-alt);border:1px solid var(--border);
       display:flex;align-items:center;gap:8px;padding:0 6px 0 11px;color:var(--text3)}
.cpath .p{flex:1;min-width:0;font-size:11.5px;color:var(--text2);white-space:nowrap;
          overflow:hidden;text-overflow:ellipsis}
.cpath .act{height:24px;padding:0 10px;flex:none;border-radius:6px;background:var(--card);
            border:1px solid var(--border);font-size:11px;color:var(--text2);display:flex;align-items:center;gap:5px}
.ctgs{display:flex;align-items:center;gap:22px;margin-top:auto}
.ctg{display:flex;align-items:center;gap:8px;font-size:11.5px;color:var(--text2)}

/* ------------------------------------------------------------------ */
/* 弹窗：遮罩 + 卡片 + 弹窗内控件（与 widgets.rs 的 modal 同一套数值） */
/* ------------------------------------------------------------------ */
.dim{position:absolute;inset:0;background:rgba(0,0,0,.588);z-index:8}
.modal{position:absolute;z-index:9;border-radius:15px;background:var(--card);border:1px solid var(--border);
       box-shadow:0 24px 70px rgba(0,0,0,.52),0 5px 16px rgba(0,0,0,.30)}
.mt{font-size:16px;font-weight:600;line-height:1.35}
.mhint{font-size:12px;color:var(--text3);line-height:1.4}
.mfield{height:34px;border-radius:6px;background:var(--card-alt);border:1px solid var(--border);
        display:flex;align-items:center;gap:8px;padding:0 10px;font-size:13px;color:var(--text)}
.mfield .ph{color:var(--text3)}
.mcb{display:flex;align-items:center;gap:8px;height:24px;font-size:13px;color:var(--text2)}
.mcb .bx{width:18px;height:18px;border-radius:4px;border:1px solid var(--text3);display:grid;place-items:center;color:#fff}
.mcb .bx.on{background:var(--accent);border-color:var(--accent)}
.mcb .bx svg{width:11px;height:11px}
.mbtn{height:32px;border-radius:10px;background:var(--card-alt);border:1px solid var(--border);
      display:inline-flex;align-items:center;justify-content:center;gap:7px;
      font-size:14px;color:var(--text);flex:none}
.mbtn.pri{background:var(--accent);border-color:var(--accent);color:#fff;font-weight:600}
.mbtn svg{width:15px;height:15px}
.mbtn.pri svg{width:16px;height:16px}
.mbtn .ai{color:var(--accent);display:grid;place-items:center;width:15px;height:15px}
.mfile{background:var(--card-alt);border-radius:8px;padding:8px 10px}
.mfile .n{font-size:13px;font-weight:600;line-height:1.3}
.mfile .d{font-size:11px;color:var(--text3);line-height:1.3;margin-top:2px}

/* 应用内文件选择器 */
.pk-head{position:absolute;left:18px;top:18px;right:18px;height:28px;display:flex;align-items:center}
.pk-ic{width:26px;height:26px;border-radius:9px;background:var(--accent);color:#fff;display:grid;place-items:center;flex:none}
.pk-ic svg{width:19px;height:19px}
.pk-title{margin-left:8px;font-size:15px;font-weight:600}
.pk-close{position:absolute;right:0;top:1px;width:26px;height:26px;display:grid;place-items:center;color:var(--text2)}
.pk-close svg{width:13px;height:13px}
.pk-up{position:absolute;left:18px;top:56px;width:100px;height:30px}
.crumbs{position:absolute;left:126px;top:56px;height:28px;display:flex;align-items:center}
.crumb{height:26px;border-radius:6px;display:flex;align-items:center;padding:0 9px;font-size:12.5px;color:var(--text2)}
.crumb.on{font-weight:600;color:var(--text)}
.csep{width:12px;text-align:center;font-size:12.5px;color:var(--text3)}
.pk-side{position:absolute;left:18px;top:96px;width:156px;height:462px;border-radius:11px;
         background:var(--card-alt);padding:7px 6px;overflow:hidden}
.pk-quick{height:28px;border-radius:7px;display:flex;align-items:center;padding:0 9px;
          margin-bottom:10px;font-size:12.5px;color:var(--text2)}
.pk-quick .ic{width:15px;height:15px;margin-right:4px;display:grid;place-items:center;color:var(--text3);flex:none}
.pk-quick .ic svg{width:15px;height:15px}
.pk-quick.on{background:var(--accent-dim);color:var(--accent)}
.pk-quick.on .ic{color:var(--accent)}
.pk-main{position:absolute;left:186px;top:96px;width:616px;height:462px;overflow:hidden}
.pk-row{height:30px;border-radius:7px;display:flex;align-items:center;padding:0 12px 0 6px;margin-bottom:10px}
.pk-row .fi{width:16px;height:16px;display:grid;place-items:center;flex:none}
.pk-row .fi svg{width:16px;height:16px}
.pk-row .nm{font-size:13px;margin-left:8px;flex:1;min-width:0;white-space:nowrap;overflow:hidden;
            text-overflow:ellipsis;color:var(--text)}
.pk-row .sz{margin-left:10px;font-family:"Cascadia Mono",Consolas,monospace;font-size:11.5px;color:var(--text3);flex:none}
.pk-row .ch{width:13px;height:13px;margin-left:10px;color:var(--text3);flex:none}
.pk-row .ch svg{width:13px;height:13px}
.pk-row.on{background:var(--accent-dim)}
.pk-row.on .nm{color:var(--accent)}
.pk-foot{position:absolute;left:18px;right:18px;bottom:18px;height:34px;display:flex;align-items:center}
.pk-pw{height:34px;border-radius:4px;display:flex;align-items:center;padding:0 8px;margin-bottom:10px}
.pk-pw .pw{font-family:"Cascadia Mono",Consolas,monospace;font-size:12.5px;color:var(--text2)}
.pk-pw .u{margin-left:auto;font-size:11px;color:var(--text3)}
.pk-hint{font-size:12px;color:var(--text3)}

/* 轻提示 */
.toast{position:absolute;left:50%;transform:translateX(-50%);height:40px;border-radius:11px;
       display:flex;align-items:center;padding:0 16px 0 14px;gap:8px;font-size:13px;z-index:7;
       box-shadow:0 4px 16px rgba(0,0,0,.20)}
.toast .ti{width:18px;height:18px;border-radius:9px;display:grid;place-items:center;flex:none}
.toast .ti svg{width:11px;height:11px}
.toast.ok{background:#F1F4F8;color:#0F1117}
.toast.ok .ti{background:rgba(15,17,23,.14)}
.toast.err{background:var(--err);color:#fff}
.toast.err .ti{background:rgba(255,255,255,.16)}

/* 拖拽落点 */
.dropdim{position:absolute;inset:0;background:rgba(15,17,23,.69);z-index:8}
.dropcard{position:absolute;left:28px;top:28px;width:1124px;height:764px;border-radius:18px;
          background:rgba(28,31,43,.95);z-index:9}
.dropcard svg.line{position:absolute;left:0;top:0}
.dropcard .tile{position:absolute;left:50%;top:calc(50% - 64px);transform:translateX(-50%);
                width:56px;height:56px;border-radius:21px;background:var(--accent);color:#fff;
                display:grid;place-items:center}
.dropcard .tile svg{width:42px;height:42px}
.dropcard .t1{position:absolute;left:0;right:0;top:calc(50% + 20px);text-align:center;
              font-size:17px;font-weight:600;line-height:22px}
.dropcard .t2{position:absolute;left:0;right:0;top:calc(50% + 48px);text-align:center;
              font-size:12.5px;color:var(--text3)}

/* 「更多」下拉 */
.moremenu{position:absolute;left:191px;top:90px;width:186px;z-index:7;padding:6px;
          border-radius:12px;background:var(--card);border:1px solid var(--border);
          box-shadow:0 18px 44px rgba(0,0,0,.52)}
.moremenu .mi{height:32px;border-radius:8px;display:flex;align-items:center;gap:9px;padding:0 10px;
              font-size:12.5px;color:var(--text2)}
.moremenu .mi svg{width:15px;height:15px;color:var(--text3)}
.moremenu .mi:hover{background:var(--hover)}

/* 浅色主题：只覆盖与色板无关的写死值 */
.win.light{--bg:#F4F6FA;--surface:#F8F9FC;--card:#FFFFFF;--card-alt:#F0F2F7;--border:#E2E5EE;
  --divider:#EAECEF;--text:#12141E;--text2:#3D4152;--text3:#757A8E;--accent:#156DF5;
  --on-accent:#FFFFFF;--sel:#E3F0FF;--accent-dim:#E3F0FF;--ok:#0F9F3D;--warn:#925C00;--err:#B81E1E}
.win.light .pdrop{border-color:#C6D1E6;background:rgba(21,109,245,.012)}
.win.light .prow .ic,.win.light .seg .ic{background:rgba(18,20,30,.055)}
.win.light .sbar{background:rgba(18,20,30,.06)}
.win.light .sbar i{background:rgba(18,20,30,.20)}
.win.light .acell .m .track{background:rgba(18,20,30,.08)}
.win.light .acell .m .fill{background:rgba(90,98,120,.55)}
.win.light .seg.on .a{color:#0E2C57}
.win.light .seg.on .b{color:#3E6598}
.win.light .seg.on .ic{background:rgba(21,109,245,.14);color:#156DF5}
.win.light .acell.on .a{color:#0E2C57}
.win.light .acell.on .m{color:#4A6A96}
.win.light .cgrid .knob{box-shadow:0 1px 3px rgba(18,20,30,.35)}

"""

NAV = [
    ("compress", "压缩 · 空"),
    ("compress2", "压缩 · 已选文件"),
    ("extract0", "解压 · 空"),
    ("extract", "解压 · 已选"),
    ("vault", "密码库"),
    ("actions", "设计规范 · 行内动作"),
    ("engine", "引擎与硬件"),
    ("integrate", "系统集成"),
    ("about", "关于"),
    ("light", "浅色主题"),
    ("more", "导航 · 更多"),
    ("drop", "拖拽落点"),
    ("toast_ok", "轻提示 · 成功"),
    ("toast_err", "轻提示 · 失败"),
    ("pick_files", "选择文件"),
    ("pick_folder", "选择文件夹"),
    ("pick_new", "新建文件夹"),
    ("conflict", "同名冲突"),
    ("pw_add", "添加密码"),
    ("pw_pick", "选择常用密码"),
    ("pw_pick_empty", "密码库为空"),
    ("task_run", "任务窗口 · 进行中"),
    ("task_done", "任务窗口 · 完成"),
    ("task_fail", "任务窗口 · 失败"),
]


def shell(body, active="压缩", dock=None, extra_class="", overlay=""):
    tabs = ""
    for name, key in [("压缩", "compress"), ("解压", "extract"), ("密码库", "vault"), ("更多", "more")]:
        on = " on" if name == active else ""
        chev = f'<span class="chev">{IC["chev"]}</span>' if name == "更多" else ""
        tabs += f'<div class="tab{on}">{name}{chev}</div>'
    if dock is None:
        dock = '<span class="dot"></span><span class="st">就绪</span><span class="r">16 线程</span>'
    # 浅色主题下主题按钮显示「切回深色」的月亮
    theme_ic = IC["moon"] if "light" in extra_class else IC["sun"]
    return f"""
<div class="win {extra_class}">
  <div class="titlebar">
    <div class="brand"><img src="logo.png"><span>MioCompression</span></div>
    <div class="wbtn min">{IC['min']}</div><div class="wbtn max">{IC['max']}</div><div class="wbtn close">{IC['x']}</div>
  </div>
  <div class="tabs">{tabs}</div>
  <div class="themebtn">{theme_ic}</div>
  {body}
  <div class="dock">{dock}</div>
  {overlay}
</div>"""


# ---------------------------------------------------------------------------
# 压缩页
# ---------------------------------------------------------------------------

# ---------------------------------------------------------------------------
# 压缩页
# ---------------------------------------------------------------------------

def cseg(title, hint, icon, on=False):
    cls = "seg on" if on else "seg"
    return (f'<div class="{cls}"><span class="ic">{icon}</span>'
            f'<div><div class="a">{title}</div><div class="b">{hint}</div></div></div>')


def calgo_cell(name, cname, speed, ratio, on=False):
    cls = "acell on" if on else "acell"
    bars = ('<span class="m"><span class="k">速度</span><span class="track">'
            f'<span class="fill" style="width:{speed}%"></span></span></span>'
            '<span class="m"><span class="k">压缩</span><span class="track">'
            f'<span class="fill" style="width:{ratio}%"></span></span></span>')
    return (f'<div class="{cls}"><div class="t"><span class="a">{name}</span>'
            f'<span class="b">{cname}</span></div><div class="mrow">{bars}</div></div>')


ALGOS = [
    ("LZ4", "极速", 100, 34), ("Snappy", "谷歌极速", 96, 38), ("Zstd", "通用最佳", 78, 66),
    ("Brotli", "文本最优", 34, 78), ("Deflate", "经典兼容", 56, 54), ("Bzip2", "块排序", 26, 72),
    ("XZ / LZMA2", "极限", 16, 88), ("Store", "仅存储", 100, 4),
]

ALGO_TAIL = {
    "LZ4": "LZ4 · 等级 0 · 解压可达数 GB/s",
    "Snappy": "Snappy · 等级 0 · 谷歌极速",
    "Zstd": "Zstd · 等级 1–22 · 原生多线程",
    "Brotli": "Brotli · 等级 0–11 · 文本最优",
    "Deflate": "Deflate · 等级 0–9 · 兼容性最好",
    "Bzip2": "Bzip2 · 等级 1–9 · 块排序",
    "XZ / LZMA2": "XZ · 等级 0–9 · 极限压缩",
    "Store": "Store · 不压缩 · 仅打包",
}


def _compress_body(top, sel, level, level_pct, out_name, fmt_desc, eta):
    segs = "".join([
        cseg("自研 .csa", "分块并行", IC["archive"], True),
        cseg("ZIP", "通用兼容", IC["file"]),
        cseg("TAR", "仅打包", IC["layers"]),
        cseg("单文件流", "无目录", IC["file"]),
    ])
    cells = "".join([calgo_cell(*a, on=(a[0] == sel)) for a in ALGOS])
    knob = (f'<span class="knob" style="left:{level_pct}%"></span>'
            if level_pct > 0 else "")
    return f"""<div class="page">
      <div class="h1">压缩</div>
      <div class="sub">拖入文件或文件夹，选一种格式，按开始。</div>
      <div class="primary ghost" style="right:118px">压缩到…</div>
      <div class="primary">{IC['play']}开始压缩</div>
      {top}
      <div class="sec" style="top:310px"><b>输出格式</b><i></i><span class="tail">{fmt_desc}</span></div>
      <div class="segcard" style="top:332px">{segs}</div>
      <div class="sec" style="top:392px"><b>压缩算法</b><i></i><span class="tail">{ALGO_TAIL[sel]}</span></div>
      <div class="agrid" style="top:414px">{cells}</div>
      <div class="cdual" style="top:528px">
        <div class="cpane">
          <div class="ttl">压缩参数</div>
          <div class="cgrid">
            <span class="l">等级</span><span class="track"><span class="fill" style="width:{level_pct}%"></span>{knob}</span><span class="v">{level}</span><span></span>
            <span class="l">线程</span><span class="track"><span class="fill" style="width:35%"></span><span class="knob" style="left:35%"></span></span><span class="v">12</span><span class="auto">自动</span>
            <span class="l">分块</span>
            <span class="seg2wrap" style="grid-column:2/5">
              <span class="seg2"><span>1M</span><span>2M</span><span class="on">4M</span><span>8M</span><span>16M</span></span>
              <span class="tg"><span class="switch"><span class="k"></span></span>BLAKE3</span>
            </span>
          </div>
        </div>
        <div class="cpane">
          <div class="ttl">输出</div>
          <div class="cpath">{IC['folder']}<span class="p">D:\\下载\\{out_name}</span><span class="act">更改</span></div>
          <div class="ctgs" style="margin-top:12px">
            <span class="ctg"><span class="switch off"><span class="k"></span></span>存到源目录</span>
            <span class="ctg"><span class="switch"><span class="k"></span></span>完成后打开</span>
          </div>
          <div class="muted" style="margin-top:10px">{eta}</div>
        </div>
      </div>
    </div>"""


def _files_top():
    rows = ""
    for name, sub, size, ic in [
        ("截图归档", "文件夹 · D:\\素材\\截图归档", "1.19 GB", "folder"),
        ("MioCompression-1.4.0-win64.zip", "ZIP 归档 · D:\\下载", "18.4 MB", "archive"),
        ("会议记录-2026Q4.docx", "Word 文档 · D:\\文档", "2.1 MB", "file"),
        ("品牌物料", "文件夹 · D:\\素材\\品牌物料", "386 MB", "folder"),
        ("账单-2026-11.pdf", "PDF 文档 · D:\\文档\\财务", "1.8 MB", "file"),
        ("image-2026-12-04-161233.png", "PNG 图片 · D:\\截图", "4.6 MB", "file"),
    ]:
        rows += (f'<div class="prow"><span class="ic">{IC[ic]}</span>'
                 f'<div style="flex:1;min-width:0"><div class="nm">{name}</div>'
                 f'<div class="sb">{sub}</div></div><span class="sz">{size}</span></div>')
    return f"""<div class="pv" style="height:236px">
      <div class="h"><span class="n">6 项 · 1.60 GB</span>
        <span class="a"><span class="btn quiet sm">添加</span><span class="btn quiet sm">清空</span></span></div>
      {rows}<div class="sbar" style="top:40px;bottom:8px"><i></i></div>
    </div>"""


def page_compress_filled():
    return shell(_compress_body(_files_top(), "Zstd", 9, 40, "截图归档.csa",
                                "自研容器 · 分块并行 · 可选校验",
                                "压缩后约 1.02 GB · 预计 42 秒"), "压缩")


def page_compress_empty():
    top = f"""<div class="pdrop"><div class="plate">{IC['upload']}</div>
        <div class="t">拖放文件或文件夹到这里</div>
        <div class="s">Ctrl+O 添加文件 · Ctrl+Shift+O 添加文件夹</div>
        <div class="btn" style="margin-top:16px">选择文件</div></div>"""
    return shell(_compress_body(top, "LZ4", "—", 0, "归档.csa",
                                "自研容器 · 分块并行 · 可选校验",
                                "选好文件后显示预计大小与耗时"), "压缩")


# ---------------------------------------------------------------------------
# 解压页
# ---------------------------------------------------------------------------

def _extract_settings(pw=True, dest="D:\\下载\\MioCompression-1.4.0-win64"):
    pw_text = ('<span class="p mono">••••••••••</span>' if pw
               else '<span class="p" style="color:var(--text3)">没有密码就留空</span>')
    return f"""<div class="card" style="top:478px;height:194px;padding:16px 18px">
      <div style="display:flex;gap:16px">
        <div style="width:484px">
          <div style="font-size:11.5px;color:var(--text3);margin-bottom:6px">解压密码</div>
          <div class="cpath" style="width:484px">{IC['lock']}{pw_text}<span class="act">{IC['eye']}</span><span class="act">密码库</span></div>
        </div>
        <div style="width:482px">
          <div style="font-size:11.5px;color:var(--text3);margin-bottom:6px">解压到</div>
          <div class="cpath" style="width:482px">{IC['folder']}<span class="p">{dest}</span><span class="act">更改</span></div>
        </div>
      </div>
      <div style="height:1px;background:var(--divider);margin:15px 0 13px"></div>
      <div class="ctgs" style="margin-top:0;gap:28px">
        <span class="ctg"><span class="switch off"><span class="k"></span></span>存到源目录</span>
        <span class="ctg"><span class="switch"><span class="k"></span></span>完成后打开</span>
        <span class="ctg"><span class="switch"><span class="k"></span></span>记住密码（存进密码库）</span>
      </div>
      <div class="muted" style="margin-top:13px;line-height:1.7">
        同名文件会逐个询问，可以选覆盖、跳过，或对剩余全部应用。<br>
        记住的密码按来源归档去重，可在「密码库」页查看与删除。
      </div>
    </div>"""


def _extract_page():
    rows = ""
    for name, meta, size in [
        ("MioCompression.exe", "可执行文件", "12.8 MB"),
        ("src/", "文件夹 · 42 个文件", "616 KB"),
        ("assets/", "文件夹 · 18 个文件", "2.4 MB"),
        ("Cargo.toml", "配置文件", "1.2 KB"),
        ("README.md", "Markdown", "8.4 KB"),
        ("docs/", "文件夹 · 12 个文件", "264 KB"),
    ]:
        ic = IC["folder"] if name.endswith("/") else IC["file"]
        rows += (f'<div class="frow"><span class="ic">{ic}</span>'
                 f'<div style="flex:1;min-width:0"><div class="nm">{name}</div></div>'
                 f'<span class="sz">{size}</span>'
                 f'<span class="sz" style="width:104px">{meta}</span></div>')

    body = f"""<div class="page">
      <div class="h1">解压</div><div class="sub">自动识别格式，安全展开到目标目录。</div>
      <div class="primary ghost" style="right:118px">解压到…</div>
      <div class="primary">{IC['play']}开始解压</div>

      <div class="card" style="top:66px;height:100px">
        <div style="display:flex;align-items:center;height:33px;padding:0 12px 0 16px">
          <span style="font-size:12px;font-weight:600;color:var(--text2)">2 个 · 1.21 GB</span>
          <span style="margin-left:auto;display:flex;gap:2px">
            <span class="btn quiet sm">添加</span><span class="btn quiet sm">清空</span></span>
        </div>
        <div class="prow"><span class="ic">{IC['archive']}</span>
          <div style="flex:1;min-width:0"><div class="nm">MioCompression-1.4.0-win64.zip</div>
          <div class="sb">ZIP 归档 · D:\\下载</div></div><span class="sz">18.4 MB</span></div>
        <div class="prow"><span class="ic">{IC['archive']}</span>
          <div style="flex:1;min-width:0"><div class="nm">backup-2026-11-30.csa</div>
          <div class="sb">MioCompression 容器 · D:\\备份</div></div><span class="sz">1.19 GB</span></div>
      </div>

      <div class="sec" style="top:176px"><b>归档内容</b><i></i><span class="tail">共 128 项 · 解压后 42.6 MB</span></div>
      <div class="card" style="top:198px;height:250px;padding:8px 8px 0">
        {rows}<div class="sbar" style="top:8px;bottom:8px"><i></i></div>
      </div>

      <div class="sec" style="top:456px"><b>解压设置</b><i></i></div>
      {_extract_settings()}
    </div>"""
    return body


def page_extract():
    return shell(_extract_page(), "解压")


def _extract_empty():
    body = f"""<div class="page">
      <div class="h1">解压</div><div class="sub">自动识别格式，安全展开到目标目录。</div>
      <div class="primary ghost" style="right:118px">解压到…</div>
      <div class="primary">{IC['play']}开始解压</div>

      <div class="pdrop" style="height:100px">
        <div style="display:flex;align-items:center;gap:10px;color:var(--text3)">
          {IC['archive']}
          <span style="font-size:12.5px;font-weight:600;color:var(--text)">拖入压缩包，或点击选择</span>
          <span style="font-size:11.5px">· 支持 zip / rar / 7z / tar / gz / csa</span>
        </div>
      </div>

      <div class="sec" style="top:176px"><b>归档内容</b><i></i><span class="tail">—</span></div>
      <div class="card" style="top:198px;height:250px;display:grid;place-items:center">
        <div style="text-align:center">
          <div style="width:44px;height:44px;margin:0 auto 12px;border-radius:12px;background:var(--card-alt);
                      display:grid;place-items:center;color:var(--text3)">{IC['archive']}</div>
          <div style="font-size:12.5px;color:var(--text2)">添加归档后，这里会列出其中的文件</div>
          <div class="muted" style="margin-top:6px">超过 5000 项时按需加载，列表内部滚动</div>
        </div>
      </div>

      <div class="sec" style="top:456px"><b>解压设置</b><i></i></div>
      {_extract_settings(pw=False, dest="自动：与压缩包同目录")}
    </div>"""
    return body


def page_extract_empty():
    return shell(_extract_empty(), "解压")


# ---------------------------------------------------------------------------
# 密码库
# ---------------------------------------------------------------------------

def _vault_page():
    rows = ""
    for pw, src, used in [
        ("Mio-2026-arch", "MioCompression-1.4.0-win64.zip", "3 次"),
        ("backup#0412", "backup-2026-11-30.csa", "1 次"),
        ("tax2025!", "tax-2025.zip", "7 次"),
        ("q3-report", "季度报告.zip", "2 次"),
        ("old-phone", "手机备份-2019.7z", "从未"),
    ]:
        rows += f"""<div class="frow" style="height:44px">
          <span class="ic">{IC['lock']}</span>
          <div style="width:200px"><div class="nm mono">••••••••••</div></div>
          <div style="flex:1;font-size:11.5px;color:var(--text3)">{src}</div>
          <div style="width:64px;font-size:11.5px;color:var(--text3)">{used}</div>
          <span class="act" style="margin-left:8px;display:flex;gap:2px">
            <span class="btn quiet sm">填入</span><span class="btn quiet sm">显示</span>
            <span class="btn quiet sm">编辑</span><span class="btn quiet sm">{IC['trash']}</span></span>
        </div>"""

    body = f"""<div class="page">
      <div class="h1">密码库</div><div class="sub">解压成功后自动收集；也可以手动保存一次性密码。</div>
      <div class="primary">{IC['plus']}添加密码</div>

      <div class="sec" style="top:62px"><b>常用密码</b><i></i><span class="tail">5 条 · 最多 40 条</span></div>
      <div class="card" style="top:86px;height:236px;padding:8px">
        {rows}
      </div>

      <div class="sec" style="top:346px"><b>这些密码保存在哪里</b><i></i>
        <span class="tail" style="color:var(--err)">清空密码库</span></div>
      <div class="card" style="top:370px;height:112px;padding:16px 18px">
        <div class="kv" style="grid-template-columns:88px 1fr;gap:9px 0">
          <span class="k">保存位置</span><span class="v mono">%APPDATA%\\MioCompression\\vault.bin</span>
          <span class="k">保护方式</span><span class="v">字节混淆，不是加密——能挡住随意一瞥，挡不住有意读取。</span>
          <span class="k">适用场景</span><span class="v">只放解压密码这类一次性信息，不要保存网银与常用账号。</span>
        </div>
      </div>
      <div style="position:absolute;left:0;top:502px;width:1000px;height:44px;border-radius:10px;
                  background:rgba(255,193,86,.08);border:1px solid rgba(255,193,86,.22);
                  display:flex;align-items:center;gap:10px;padding:0 14px;color:var(--warn);font-size:12px">
        {IC['warn']}<span style="color:#E8C58A">密码以明文语义保存，只是做了混淆。共用电脑请勿使用此功能。</span>
      </div>

      <div class="sec" style="top:568px"><b>自动收集规则</b><i></i></div>
      <div class="card" style="top:592px;height:96px;padding:16px 18px;display:flex;gap:40px">
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">什么时候写入</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">解压成功后自动加入，失败的密码不会保存。</div></div>
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">去重</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">同一密码只保留一条，重复使用会刷新最近使用时间。</div></div>
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">上限</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">最多 40 条，超出后淘汰最久未使用的那条。</div></div>
      </div>
    </div>"""
    return body


def page_vault():
    return shell(_vault_page(), "密码库")


# ---------------------------------------------------------------------------
# 设计规范：行内动作
# ---------------------------------------------------------------------------

def _actions_page():
    def row(name, note, size, actions):
        acts = "".join(
            f'<span class="btn quiet sm">{a}</span>' for a in actions
        )
        return f"""<div class="frow" style="height:44px">
          <span class="ic">{IC['archive']}</span>
          <div style="width:250px"><div class="nm">{name}</div>
            <div class="muted" style="font-size:10.5px">{note}</div></div>
          <div style="flex:1"></div>
          <div style="width:64px;font-size:11px;color:var(--text3);text-align:right">{size}</div>
          <span class="act" style="margin-left:14px;display:flex;gap:2px">{acts}</span>
        </div>"""

    rows = row(
        "072project_The Demon King's Reclusive Strategist_CN.zip",
        "ZIP 文档 · C:\\Users\\mioru\\Downloads",
        "16.7 MB",
        ["打开", IC["trash"]],
    ) + row(
        "backup-2026-11-30.csa",
        "CSA 文档 · D:\\备份",
        "357 MB",
        ["打开", IC["trash"]],
    )

    body = f"""<div class="page">
      <div class="h1">行内动作</div>
      <div class="sub">列表行尾的动作统一用这一款：无边框文字按钮 + 末尾图标按钮，hover 才浮出底色。</div>

      <div class="sec" style="top:62px"><b>归档行</b><i></i>
        <span class="tail">主操作在左，删除在最右</span></div>
      <div class="card" style="top:86px;height:132px;padding:8px">{rows}</div>

      <div class="sec" style="top:242px"><b>密码库行</b><i></i>
        <span class="tail">同一套度量，动作更多</span></div>
      <div class="card" style="top:266px;height:88px;padding:8px">
        <div class="frow" style="height:44px">
          <span class="ic">{IC['lock']}</span>
          <div style="width:200px"><div class="nm mono">••••••••••</div></div>
          <div style="flex:1;font-size:11.5px;color:var(--text3)">MioCompression-1.4.0-win64.zip</div>
          <div style="width:64px;font-size:11.5px;color:var(--text3)">3 次</div>
          <span class="act" style="margin-left:8px;display:flex;gap:2px">
            <span class="btn quiet sm">填入</span><span class="btn quiet sm">显示</span>
            <span class="btn quiet sm">编辑</span><span class="btn quiet sm">{IC['trash']}</span></span>
        </div>
      </div>

      <div class="sec" style="top:378px"><b>度量与规则</b><i></i></div>
      <div class="card" style="top:402px;height:168px;padding:16px 18px">
        <div class="kv" style="grid-template-columns:96px 1fr;gap:10px 0">
          <span class="k">高度</span><span class="v">24px；文字 11.5，居中</span>
          <span class="k">间距</span><span class="v">动作之间 2px，与大小/统计之间 12–14px</span>
          <span class="k">底色</span><span class="v">默认透明；hover 浮出 text 22/255 的底色，圆角 6</span>
          <span class="k">位置</span><span class="v">行尾右对齐；主操作在左，删除图标永远在最右</span>
          <span class="k">禁用</span><span class="v">文字降到 110/255，不响应点击，不用主色</span>
          <span class="k">主色</span><span class="v">一页只允许一个 primary；行内动作一律 quiet，不抢按钮</span>
        </div>
      </div>
    </div>"""
    return body


def page_actions():
    return shell(_actions_page(), "设计规范 · 行内动作")


# ---------------------------------------------------------------------------
# 引擎与硬件
# ---------------------------------------------------------------------------

def page_engine():
    isa = "".join([f'<span class="chip acc">{x}</span>' for x in ["AVX2", "AVX-512", "SHA-NI", "BMI2", "AES-NI"]])
    left = f"""
      <div class="card" style="top:62px;width:612px;height:184px;padding:16px 18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">处理器</span>
          <span class="chip acc">AVX-512 · 已启用</span>
        </div>
        <div style="margin-top:10px;font-size:11.5px;color:var(--text3)">AMD Ryzen 9 7950X 16-Core Processor</div>
        <div style="display:grid;grid-template-columns:repeat(4,1fr);gap:10px;margin-top:14px">
          <div><div style="font-size:18px;font-weight:600">16</div><div class="muted">物理核心</div></div>
          <div><div style="font-size:18px;font-weight:600">32</div><div class="muted">逻辑处理器</div></div>
          <div><div style="font-size:18px;font-weight:600">64<span style="font-size:11px;color:var(--text3)"> GB</span></div><div class="muted">物理内存</div></div>
          <div><div style="font-size:18px;font-weight:600">11</div><div class="muted">Windows</div></div>
        </div>
        <div style="display:flex;align-items:center;gap:6px;margin-top:14px">
          <span class="muted" style="width:52px">指令集</span>{isa}
        </div>
      </div>

      <div class="card" style="top:262px;width:612px;height:148px;padding:16px 18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">硬件加速</span>
          <span class="chip mute">运行时探测</span>
        </div>
        <div style="display:flex;align-items:center;height:34px;border-bottom:1px solid var(--divider);margin-top:8px">
          <span style="font-size:12px;color:var(--text2);width:150px">BLAKE3 校验</span>
          <span class="mono" style="font-size:11.5px;color:var(--text3);flex:1">AVX-512 向量化 + rayon 分片</span>
          <span class="chip ok">生效</span>
        </div>
        <div style="display:flex;align-items:center;height:34px">
          <span style="font-size:12px;color:var(--text2);width:150px">解码派发</span>
          <span class="mono" style="font-size:11.5px;color:var(--text3);flex:1">多后端并行</span>
          <span class="chip ok">32 线程</span>
        </div>
      </div>

      <div class="card" style="top:426px;width:612px;height:144px;padding:16px 18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">默认参数</span>
          <span class="chip mute">每次任务可在压缩页调整</span>
        </div>
        <div style="display:flex;align-items:center;height:31px;border-bottom:1px solid var(--divider);margin-top:6px">
          <span style="font-size:12px;color:var(--text2);width:132px">线程</span>
          <span class="mono" style="font-size:11.5px;color:var(--text3);flex:1">物理核心数 · 自动</span>
          <span class="mono" style="font-size:11.5px;color:var(--text2)">16</span>
        </div>
        <div style="display:flex;align-items:center;height:31px;border-bottom:1px solid var(--divider)">
          <span style="font-size:12px;color:var(--text2);width:132px">分块大小</span>
          <span class="mono" style="font-size:11.5px;color:var(--text3);flex:1">吞吐与内存的平衡点</span>
          <span class="mono" style="font-size:11.5px;color:var(--text2)">4 MB</span>
        </div>
        <div style="display:flex;align-items:center;height:31px">
          <span style="font-size:12px;color:var(--text2);width:132px">BLAKE3 校验</span>
          <span class="mono" style="font-size:11.5px;color:var(--text3);flex:1">压缩完成后校验一遍</span>
          <span class="mono" style="font-size:11.5px;color:var(--ok)">开</span>
        </div>
      </div>"""

    algos = [("LZ4", "0–0", "lz4_flex", "—", 100, 34), ("Snappy", "0–0", "snap", "—", 96, 38),
             ("Zstd", "1–22", "zstd", "原生", 78, 66), ("Brotli", "0–11", "brotli", "—", 34, 78),
             ("Deflate", "0–9", "flate2", "—", 56, 54), ("Bzip2", "1–9", "bzip2", "—", 26, 72),
             ("XZ / LZMA2", "0–9", "lzma", "—", 16, 88), ("Store", "—", "内置", "—", 100, 4)]
    rows = ""
    for name, lv, backend, mt, sp, ra in algos:
        rows += f"""<div style="display:flex;align-items:center;height:34px;border-bottom:1px solid var(--divider)">
          <span style="width:104px;font-size:12.5px">{name}</span>
          <span class="mono" style="width:56px;font-size:11.5px;color:var(--text3)">{lv}</span>
          <span style="flex:1;font-size:11.5px;color:var(--text3)">{backend}</span>
          <span style="width:44px;font-size:11px;color:{'var(--ok)' if mt != '—' else 'var(--text3)'}">{mt}</span>
          <span style="width:86px;display:flex;gap:3px;justify-content:flex-end">
            <span title="速度" style="width:44px;height:4px;border-radius:2px;background:var(--card-alt)">
              <span style="display:block;height:4px;width:{sp}%;border-radius:2px;background:rgba(150,156,172,.85)"></span></span>
            <span title="压缩率" style="width:44px;height:4px;border-radius:2px;background:var(--card-alt)">
              <span style="display:block;height:4px;width:{ra}%;border-radius:2px;background:rgba(150,156,172,.85)"></span></span>
          </span>
        </div>"""

    right = f"""
      <div class="card" style="left:628px;top:62px;width:372px;height:384px;padding:16px 18px">
        <div style="font-size:13px;font-weight:600">算法与后端</div>
        <div class="muted" style="margin-top:4px">等级区间 · 实现库 · 原生多线程 · 速度 / 压缩率</div>
        <div style="margin-top:10px">{rows}</div>
      </div>
      <div class="card" style="left:628px;top:462px;width:372px;height:108px;padding:16px 18px">
        <div style="font-size:13px;font-weight:600">外观</div>
        <div style="display:flex;align-items:center;justify-content:space-between;margin-top:12px">
          <span style="display:flex;gap:2px;background:var(--card-alt);padding:2px;border-radius:8px">
            <span style="padding:4px 16px;font-size:11.5px;color:var(--text3)">浅色</span>
            <span style="padding:4px 16px;font-size:11.5px;background:var(--sel);border-radius:6px">深色</span>
          </span>
          <span class="muted" style="width:150px;text-align:right;line-height:1.5">标题栏与内容同色</span>
        </div>
      </div>"""

    body = f"""<div class="page">
      <div class="h1">引擎与硬件</div>
      <div class="sub">这台机器实际能跑多快，取决于下面这些数字。</div>
      {left}{right}
      <div class="card" style="top:600px;height:96px;padding:16px 18px;display:flex;gap:40px">
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">指令集</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">启动时按 CPUID 探测一次；有 AVX-512 时校验走 512 位路径，没有则回落到 AVX2 / 标量。</div></div>
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">线程</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">默认取物理核心数；超过核心数时收益递减，只在 I/O 等待多的场景有意义。</div></div>
        <div style="flex:1"><div style="font-size:12px;font-weight:600;color:var(--text2)">分块</div>
          <div class="muted" style="margin-top:6px;line-height:1.65">块越大压缩率越高、并行粒度越粗；4 MB 是吞吐与内存占用的平衡点。</div></div>
      </div>
    </div>"""
    return shell(body, "更多")


# ---------------------------------------------------------------------------
# 系统集成
# ---------------------------------------------------------------------------

def page_integrate():
    body = f"""<div class="page">
      <div class="h1">系统集成</div>
      <div class="sub">把 MioCompression 接进资源管理器的右键与「打开方式」。</div>

      <div class="card" style="top:62px;width:640px;height:212px;padding:18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">文件关联与图标</span>
          <span class="chip ok">已启用 · 12/12</span>
        </div>
        <div style="margin-top:10px;font-size:12.5px;color:var(--text2);line-height:1.7">
          启用后，MioCompression 会出现在「打开方式」候选列表里，并接管 .csa 的默认打开方式；
          同时可以把 12 种格式的图标换成 MioCompression 的配色版本。
        </div>
        <div style="display:flex;gap:8px;margin-top:16px">
          <span class="btn accent">{IC['check']}启用 / 修复</span>
          <span class="btn">{IC['trash']}移除关联</span>
          <span class="btn">{IC['gear']}默认应用设置</span>
        </div>
        <div style="margin-top:14px">
          <span class="tg"><span class="cb on">{IC['check']}</span>同时接管这 12 种格式的图标（即使默认程序还不是它）</span>
        </div>
      </div>

      <div class="card" style="top:290px;width:640px;height:212px;padding:18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">Windows 11 右键菜单</span>
          <span class="chip ok">已安装</span>
        </div>
        <div style="margin-top:10px;font-size:12.5px;color:var(--text2);line-height:1.7">
          在文件或文件夹上点右键，「显示更多选项」之上会出现「用 MioCompression 压缩」。
          新菜单只认带包标识的程序，安装时会为当前用户注册一个稀疏包：不需要管理员，也不会出现在卸载列表里。
        </div>
        <div style="display:flex;gap:8px;margin-top:16px">
          <span class="btn accent">{IC['layers']}安装右键菜单</span>
          <span class="btn">{IC['trash']}卸载</span>
        </div>
        <div class="muted" style="margin-top:12px">若新菜单没有出现，右键项会退回到「显示更多选项」里，功能仍然可用。</div>
      </div>

      <div class="card" style="left:660px;top:62px;width:340px;height:176px;padding:16px 18px">
        <div style="font-size:13px;font-weight:600">当前状态</div>
        <div style="margin-top:12px;display:flex;flex-direction:column;gap:11px">
          <div style="display:flex;align-items:center;gap:9px;font-size:12px">
            <span style="width:7px;height:7px;border-radius:4px;background:var(--ok)"></span>格式关联<span style="margin-left:auto;color:var(--text3)">12/12</span></div>
          <div style="display:flex;align-items:center;gap:9px;font-size:12px">
            <span style="width:7px;height:7px;border-radius:4px;background:var(--ok)"></span>右键菜单<span style="margin-left:auto;color:var(--text3)">已注册</span></div>
          <div style="display:flex;align-items:center;gap:9px;font-size:12px">
            <span style="width:7px;height:7px;border-radius:4px;background:var(--ok)"></span>COM 组件<span style="margin-left:auto;color:var(--text3)">已就绪</span></div>
          <div style="display:flex;align-items:center;gap:9px;font-size:12px">
            <span style="width:7px;height:7px;border-radius:4px;background:var(--warn)"></span>图标接管<span style="margin-left:auto;color:var(--text3)">未勾选</span></div>
        </div>
      </div>

      <div class="card" style="left:660px;top:254px;width:340px;height:248px;padding:16px 18px">
        <div style="font-size:13px;font-weight:600">为什么需要稀疏包</div>
        <div style="margin-top:10px;font-size:12px;color:var(--text3);line-height:1.75">
          Windows 11 的新右键菜单只接受带「包标识」的程序。安装时会在当前用户下注册一个只含清单的稀疏包，
          再让 COM 服务器指向程序目录里的 DLL——这样既不用管理员权限，也不会在系统里留下安装记录。<br><br>
          卸载时把这个包移除即可，注册表项一并清理。
        </div>
      </div>

      <div class="card" style="top:620px;width:1000px;height:112px;padding:16px 18px">
        <div style="display:flex;align-items:center;gap:10px">
          <span style="font-size:13px;font-weight:600">命令行</span>
          <span class="muted">批处理与脚本可以直接调用，不弹界面</span>
        </div>
        <div class="mono" style="margin-top:10px;font-size:11.5px;color:var(--text2);line-height:1.9">
          MioCompression.exe --extract &lt;归档&gt; [-o 目标目录] [-p 密码]<br>
          MioCompression.exe --list &lt;归档&gt; [-p 密码]
        </div>
      </div>
    </div>"""
    return shell(body, "更多")


# ---------------------------------------------------------------------------
# 关于
# ---------------------------------------------------------------------------

def page_about():
    body = f"""<div class="page">
      <div class="h1">关于</div>
      <div class="sub">版本信息、格式支持范围，以及它为什么这么快。</div>

      <div class="card" style="top:62px;height:148px;padding:20px 22px;display:flex;gap:18px">
        <img src="logo.png" style="width:64px;height:64px">
        <div>
          <div style="font-size:18px;font-weight:600">MioCompression · 压缩工坊</div>
          <div class="muted" style="margin-top:5px">版本 1.4.0 · Rust 2021 构建 · 仅支持 Windows 10/11 x64</div>
          <div style="margin-top:12px;font-size:12.5px;color:var(--text2);line-height:1.7;max-width:760px">
            一款以「吃满现代硬件」为设计目标的压缩工具。核心思路是把压缩任务切分成可并行的小块，
            让单线程编码器也能用上全部核心；同时对校验、内存拷贝、指令集选择做了针对性优化。
          </div>
        </div>
      </div>

      <div class="sec" style="top:232px"><b>支持的格式</b><i></i></div>
      <div class="card" style="top:256px;height:172px;padding:18px 20px">
        <div class="kv" style="grid-template-columns:84px 1fr;gap:14px 0">
          <span class="k">压缩输出</span><span class="v" style="line-height:1.7">17 种：.csa（自研并行容器）· .zip · .tar / .tar.zst / .tar.gz / .tar.xz / .tar.bz2 / .tar.lz4 / .tar.br / .tar.sz · 单文件流 .zst / .gz / .xz / .bz2 / .lz4 / .br / .sz</span>
          <span class="k">解压识别</span><span class="v" style="line-height:1.7">.csa .zip .rar .tar .tar.* .gz .xz .bz2 .zst .lz4 .br（含 RAR4/RAR5 固实包、加密 ZIP / RAR；按魔数识别，改扩展名也能解）</span>
          <span class="k">完整性</span><span class="v">分块 CRC32（硬件加速）+ 整文件 BLAKE3（可关闭）</span>
        </div>
      </div>

      <div class="sec" style="top:450px"><b>构建信息</b><i></i></div>
      <div class="card" style="top:474px;height:84px;padding:16px 20px;display:flex;align-items:center;gap:28px">
        <span class="muted">界面 egui 0.31</span>
        <span class="muted">引擎 zstd / brotli / xz / bzip2 / lz4 / snappy</span>
        <span class="muted">校验 BLAKE3 + CRC32</span>
        <span class="muted" style="margin-left:auto">© 2026 Mio</span>
      </div>
    </div>"""
    return shell(body, "更多")


# ---------------------------------------------------------------------------
# 任务窗口
# ---------------------------------------------------------------------------

def task_window(state):
    if state == "run":
        head_t = "正在压缩"
        head_s = "3 / 128"
        pct = "62"
        bar = 62
        meta = "已用 00:42 · 剩余约 00:26 · 3.4 GB / 5.6 GB · 132 MB/s"
        rows = [
            ("done", "MioCompression.exe", "12.8 MB", "完成"),
            ("done", "src/widgets.rs", "184 KB", "完成"),
            ("run", "assets/hero.png", "2.4 MB", "进行中"),
            ("wait", "assets/icon.png", "96 KB", "等待"),
            ("wait", "README.md", "8.4 KB", "等待"),
        ]
        foot = '<span class="btn">暂停</span><span class="btn">后台运行</span><span class="btn" style="margin-left:auto;border-color:#4A2A2E;color:#FF9A9A">取消</span>'
        foot_hint = "取消后已写入的文件会保留"
    elif state == "done":
        head_t = "压缩完成"
        head_s = "128 / 128"
        pct = "100"
        bar = 100
        meta = "用时 01:08 · 5.6 GB → 2.9 GB · 节省 48.2%"
        rows = [
            ("done", "assets/hero.png", "2.4 MB", "完成"),
            ("done", "assets/icon.png", "96 KB", "完成"),
            ("done", "README.md", "8.4 KB", "完成"),
            ("done", "Cargo.lock", "42 KB", "完成"),
            ("done", "src/main.rs", "18 KB", "完成"),
        ]
        foot = f'<span class="btn">{IC["folder"]}打开所在文件夹</span><span class="btn accent" style="margin-left:auto">关闭</span>'
        foot_hint = "产物：D:\\下载\\截图归档.csa"
    else:
        head_t = "压缩失败"
        head_s = "37 / 128"
        pct = "29"
        bar = 29
        meta = "已用 00:19 · 462 MB / 5.6 GB"
        rows = [
            ("done", "MioCompression.exe", "12.8 MB", "完成"),
            ("fail", "assets/locked.db", "—", "被占用"),
            ("wait", "assets/hero.png", "2.4 MB", "已跳过"),
            ("wait", "README.md", "8.4 KB", "已跳过"),
        ]
        foot = f'<span class="btn">{IC["folder"]}打开输出目录</span><span class="btn" style="margin-left:auto">重试</span><span class="btn accent">关闭</span>'
        foot_hint = "已完成的 36 个文件保留在输出目录"

    icon = {"done": '<span style="color:var(--ok)">' + IC["check"] + "</span>",
            "run": '<span style="width:6px;height:6px;border-radius:3px;background:var(--accent);display:inline-block"></span>',
            "fail": '<span style="color:var(--err)">' + IC["x"] + "</span>",
            "wait": '<span style="width:6px;height:6px;border-radius:3px;border:1px solid var(--text3);display:inline-block"></span>'}[state if state != "run" else "run"]

    rows_html = ""
    for st, name, size, word in rows:
        ic = {"done": '<span style="color:var(--ok)">' + IC["check"] + "</span>",
              "run": '<span style="width:7px;height:7px;border-radius:4px;background:var(--accent);display:inline-block"></span>',
              "fail": '<span style="color:var(--err)">' + IC["warn"] + "</span>",
              "wait": '<span style="width:7px;height:7px;border-radius:4px;border:1px solid #4A4F60;display:inline-block"></span>'}[st]
        color = "var(--err)" if st == "fail" else ("var(--text3)" if st == "wait" else "var(--text2)")
        rows_html += f"""<div style="display:flex;align-items:center;gap:10px;height:38px;border-bottom:1px solid rgba(37,40,52,.7)">
          <span style="width:16px;display:grid;place-items:center">{ic}</span>
          <span style="flex:1;font-size:12px;color:{color}">{name}</span>
          <span style="width:66px;text-align:right;font-size:11px;color:var(--text3)">{size}</span>
          <span style="width:52px;text-align:right;font-size:11px;color:{color}">{word}</span>
        </div>"""

    err = ""
    if state == "fail":
        err = f"""<div style="margin-top:12px;display:flex;gap:10px;padding:10px 12px;border-radius:9px;
                    background:rgba(255,92,92,.09);border:1px solid rgba(255,92,92,.28);color:#FFB3B3;font-size:11.5px;line-height:1.6">
          <span style="flex:none;margin-top:1px">{IC['warn']}</span>
          <span>无法读取 <span class="mono">assets\\locked.db</span>：文件正被另一个程序占用。关闭占用它的程序后可以重试，其余文件不会重复处理。</span>
        </div>"""

    cur = ""
    if state == "run":
        cur = f"""<div style="margin-top:14px">
          <div style="display:flex;align-items:center;font-size:11px;color:var(--text3);margin-bottom:6px">
            <span>当前文件</span><span class="mono" style="color:var(--text2);margin-left:8px">assets/hero.png</span>
            <span style="margin-left:auto">1.5 MB / 2.4 MB</span></div>
          <div class="pbar" style="height:4px"><i style="height:4px;width:63%"></i></div>
        </div>"""

    body = f"""<div class="backdrop"></div>
    <div class="taskwin">
      <div class="tw-head">
        <img src="logo.png"><span class="t">压缩任务</span><span class="s">· {head_s}</span>
        <span style="margin-left:auto;display:flex"><span class="wbtn close" style="position:relative;width:36px;height:34px">{IC['x']}</span></span>
      </div>
      <div class="tw-body">
        <div style="display:flex;align-items:flex-end">
          <div>
            <div style="font-size:17px;font-weight:600">{head_t}</div>
            <div style="font-size:11.5px;color:var(--text3);margin-top:4px">{meta}</div>
          </div>
          <div style="margin-left:auto;font-family:'Cascadia Mono',Consolas,monospace;font-size:30px;line-height:1;
                      color:{'var(--err)' if state=='fail' else ('var(--ok)' if state=='done' else 'var(--accent)')}">{pct}<span style="font-size:14px;color:var(--text3)">%</span></div>
        </div>
        <div class="pbar" style="margin-top:12px"><i style="width:{bar}%;background:{'var(--err)' if state=='fail' else ('var(--ok)' if state=='done' else 'var(--accent)')}"></i></div>
        {cur}
        {err}
        <div style="margin-top:16px">{rows_html}</div>
      </div>
      <div class="tw-foot">
        <span style="font-size:11px;color:var(--text3)">{foot_hint}</span>
        <span style="margin-left:auto;display:flex;gap:8px">{foot}</span>
      </div>
    </div>"""
    return f'<div class="win">{body}</div>'


# ---------------------------------------------------------------------------
# 第二轮：弹窗、覆盖层与状态
# ---------------------------------------------------------------------------

IC["moon"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M20.5 14.8A8.6 8.6 0 019.2 3.5 8.6 8.6 0 1020.5 14.8z"/></svg>'
IC["fileplus"] = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M6 3.5h7.5L19 9v11.5H6z"/><path d="M13.5 3.5V9H19"/><path d="M12 12v5M9.5 14.5h5"/></svg>'
IC["arrowup"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M6.5 10.5L12 5l5.5 5.5"/></svg>'
IC["chevright"] = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 5.5l6.5 6.5-6.5 6.5"/></svg>'
IC["folderplus"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><path d="M3.5 7.5a2 2 0 012-2h3.6l1.8 2h7.6a2 2 0 012 2v7.5a2 2 0 01-2 2H5.5a2 2 0 01-2-2z"/><path d="M12 10.5v4.5M9.8 12.8h4.4"/></svg>'
IC["monitor"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><rect x="3" y="4.5" width="18" height="12" rx="1.8"/><path d="M9 20h6M12 16.5V20"/></svg>'
IC["download"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v10M8 10.5l4 4 4-4"/><path d="M5 19h14"/></svg>'
IC["image"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="15" rx="2"/><circle cx="8.6" cy="9.6" r="1.5"/><path d="M4.5 17l4.6-5 3.2 3.6 2.4-2.8 4.8 4.2"/></svg>'
IC["drive"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><rect x="3" y="6.5" width="18" height="11" rx="2"/><path d="M3 12.5h18"/><circle cx="7" cy="14.5" r=".9" fill="currentColor" stroke="none"/></svg>'
IC["info"] = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5M12 7.8v.2"/></svg>'

KIND_COL = {
    "zip": "#9B5DEE", "csa": "#9B5DEE", "rar": "#9B5DEE",
    "png": "#0F9B3C", "jpg": "#0F9B3C", "mp4": "#E83B2A",
    "txt": "#0F7BD9", "md": "#0F7BD9", "exe": "#7C5CD4", "doc": "#7D8296",
}


def _compress_filled_body():
    return _compress_body(_files_top(), "Zstd", 9, 40, "截图归档.csa",
                          "自研容器 · 分块并行 · 可选校验",
                          "压缩后约 1.02 GB · 预计 42 秒")


def _dock_wait():
    return ('<span class="dot" style="background:var(--accent)"></span>'
            '<span class="st">等待确认同名文件…</span>'
            '<span class="r" style="display:flex;align-items:center;gap:10px">'
            '<span class="btn sm" style="height:20px;font-size:11px">查看进度</span>'
            '<span>16 线程</span></span>')


# ---------------------------------------------------------------------------
# 应用内文件选择器
# ---------------------------------------------------------------------------

PICK_ROWS = [
    ("素材", "dir", ""),
    ("备份", "dir", ""),
    ("MioCompression-1.4.0-win64.zip", "zip", "18.4 MB"),
    ("backup-2026-11-30.csa", "csa", "1.19 GB"),
    ("截图归档.csa", "csa", "842 MB"),
    ("会议记录-2026Q4.docx", "doc", "2.1 MB"),
    ("账单-2026-11.pdf", "doc", "1.8 MB"),
    ("image-2026-12-04-161233.png", "png", "4.6 MB"),
    ("产品演示.mp4", "mp4", "128 MB"),
    ("setup.exe", "exe", "42 MB"),
    ("项目说明.txt", "txt", "3.2 KB"),
    ("合同模板.docx", "doc", "286 KB"),
]
PICK_SEL = {4, 7}


def _pk_row(name, kind, size, sel):
    if kind == "dir":
        ic = IC["folder"]
        col = "var(--accent)"
        tail = f'<span class="ch">{IC["chevright"]}</span>'
    else:
        ic = IC["file"]
        col = KIND_COL.get(kind, "var(--text3)")
        tail = f'<span class="sz">{size}</span>'
    cls = "pk-row on" if sel else "pk-row"
    return (f'<div class="{cls}"><span class="fi" style="color:{col}">{ic}</span>'
            f'<span class="nm">{name}</span>{tail}</div>')


def _picker(mode="files", new=False):
    folder = mode == "folder"
    rows = "".join(
        _pk_row(n, k, s, (not folder) and i in PICK_SEL)
        for i, (n, k, s) in enumerate(PICK_ROWS)
    )
    quick = [("桌面", "monitor", False), ("下载", "download", True),
             ("文档", "file", False), ("图片", "image", False), ("此电脑", "drive", False)]
    quick_html = "".join(
        f'<div class="pk-quick{" on" if on else ""}"><span class="ic">{IC[ic]}</span>{name}</div>'
        for name, ic, on in quick
    )
    head = "文件夹" if folder else "文件"
    if new:
        # 新建文件夹时复用底部那一行：不再在列表和底栏之间硬塞第二行按钮，
        # 否则会出现两个「取消」紧贴在一起，列表也被挤掉 40px。
        foot = f"""<div class="pk-foot">
          <div class="mfield" style="width:560px">新建文件夹</div>
          <span style="margin-left:auto;display:flex;gap:16px">
            <span class="mbtn pri" style="width:116px">{IC['check']}创建</span>
            <span class="mbtn" style="width:76px">取消</span></span>
        </div>"""
    elif folder:
        foot = f"""<div class="pk-foot">
          <span class="mbtn" style="width:86px"><span class="ai">{IC['folderplus']}</span>新建</span>
          <span class="pk-hint" style="margin-left:22px">将使用当前文件夹</span>
          <span style="margin-left:auto;display:flex;gap:16px">
            <span class="mbtn pri" style="width:156px">{IC['check']}选择当前文件夹</span>
            <span class="mbtn" style="width:76px">取消</span></span>
        </div>"""
    else:
        foot = f"""<div class="pk-foot">
          <span class="pk-hint">已选 2 项</span>
          <span style="margin-left:auto;display:flex;gap:16px">
            <span class="mbtn pri" style="width:116px">{IC['plus']}添加 2 项</span>
            <span class="mbtn" style="width:76px">取消</span></span>
        </div>"""
    return f"""<div class="dim"></div>
<div class="modal" style="left:180px;top:100px;width:820px;height:620px;padding:18px">
  <div class="pk-head">
    <span class="pk-ic">{IC['folder' if folder else 'fileplus']}</span>
    <span class="pk-title">选择{head}</span>
    <span class="pk-close">{IC['x']}</span>
  </div>
  <span class="mbtn pk-up" style="width:100px;height:30px"><span class="ai">{IC['arrowup']}</span>上一级</span>
  <div class="crumbs"><span class="crumb">此电脑</span><span class="csep">›</span>
    <span class="crumb on">下载</span></div>
  <div class="pk-side">{quick_html}</div>
  <div class="pk-main">{rows}
    <div class="sbar" style="right:2px;top:0;bottom:0;height:462px"><i style="height:132px"></i></div>
  </div>
  {foot}
</div>"""


# ---------------------------------------------------------------------------
# 同名冲突 / 密码弹窗
# ---------------------------------------------------------------------------

def _conflict():
    return f"""<div class="dim"></div>
<div class="modal" style="left:355px;top:276px;width:470px;height:268px;padding:20px">
  <div style="display:flex;align-items:center">
    <span class="mt">同名文件冲突</span>
    <span class="chip warn" style="margin-left:auto;border-radius:10px">压缩输出</span>
  </div>
  <div class="mhint" style="margin-top:16px">目标目录里已经存在同名归档，要覆盖它吗？</div>
  <div class="mfile" style="margin-top:20px">
    <div class="n">截图归档.csa</div>
    <div class="d">D:\\下载</div>
  </div>
  <div class="mcb" style="margin-top:20px"><span class="bx"></span>剩余同名文件按同样方式处理</div>
  <div style="display:flex;gap:16px;margin-top:26px">
    <span class="mbtn pri" style="width:116px">{IC['check']}覆盖</span>
    <span class="mbtn" style="width:86px"><span class="ai">{IC['chevright']}</span>跳过</span>
    <span class="mbtn" style="width:86px"><span class="ai">{IC['x']}</span>取消</span>
  </div>
</div>"""


def _pw_add():
    return f"""<div class="dim"></div>
<div class="modal" style="left:380px;top:267px;width:420px;height:286px;padding:20px">
  <div class="mt">添加密码</div>
  <div class="mhint" style="margin-top:14px">只需要密码本身；解压时会在密码框里自动填入。</div>
  <div class="mfield" style="margin-top:22px">Mio-2026-arch</div>
  <div class="mcb" style="margin-top:18px"><span class="bx on">{IC['check']}</span>显示明文</div>
  <div style="margin-top:18px;display:flex;align-items:center;gap:6px;font-size:12px;color:var(--err)">
    <span style="width:13px;height:13px;display:grid;place-items:center">{IC['warn']}</span>这个密码已经在库里了
  </div>
  <div style="display:flex;gap:16px;margin-top:26px">
    <span class="mbtn pri" style="width:116px">{IC['check']}保存</span>
    <span class="mbtn" style="width:76px">取消</span>
  </div>
</div>"""


PW_ROWS = [("••••••••••••  (12 位)", 3), ("•••••••••••  (11 位)", 1), ("••••••••  (8 位)", 7),
           ("•••••••••  (9 位)", 2), ("•••••••••  (9 位)", 1), ("••••••••••  (10 位)", 1)]


def _pw_pick():
    rows = "".join(
        f'<div class="pk-pw"><span class="pw">{shown}</span><span class="u">用过 {n} 次</span></div>'
        for shown, n in PW_ROWS
    )
    return f"""<div class="dim"></div>
<div class="modal" style="left:370px;top:210px;width:440px;height:400px;padding:20px">
  <div class="mt">选择常用密码</div>
  <div style="margin-top:20px">{rows}</div>
  <div style="margin-top:22px"><span class="mbtn" style="width:76px">取消</span></div>
</div>"""


def _pw_pick_empty():
    return f"""<div class="dim"></div>
<div class="modal" style="left:370px;top:322px;width:440px;height:176px;padding:20px">
  <div class="mt">选择常用密码</div>
  <div class="mhint" style="margin-top:20px">密码库还是空的。勾选「存入常用密码库」解压一次即可收录。</div>
  <div style="margin-top:18px"><span class="mbtn" style="width:76px">取消</span></div>
</div>"""


# ---------------------------------------------------------------------------
# 覆盖层与状态
# ---------------------------------------------------------------------------

def _drop():
    return f"""<div class="dropdim"></div>
<div class="dropcard">
  <svg class="line" width="1124" height="764"><rect x="1" y="1" width="1122" height="762" rx="17"
    fill="none" stroke="#3B8DFF" stroke-width="2" stroke-dasharray="9 8"/></svg>
  <div class="tile">{IC['fileplus']}</div>
  <div class="t1">松开即可添加到输入列表</div>
  <div class="t2">文件与文件夹都可以；解析后直接开始压缩</div>
</div>"""


def _toast(text, err=False):
    cls = "toast err" if err else "toast ok"
    ic = "warn" if err else "check"
    return f'<div class="{cls}" style="top:684px"><span class="ti">{IC[ic]}</span>{text}</div>'


def _more_menu():
    items = [("引擎与硬件", "gear"), ("系统集成", "layers"), ("关于", "info")]
    lis = "".join(f'<div class="mi">{IC[ic]}{name}</div>' for name, ic in items)
    return f'<div class="moremenu">{lis}</div>'


def page_pick_files():
    return shell(_compress_filled_body(), "压缩", overlay=_picker("files"))


def page_pick_folder():
    return shell(_compress_filled_body(), "压缩", overlay=_picker("folder"))


def page_pick_new():
    return shell(_compress_filled_body(), "压缩", overlay=_picker("folder", new=True))


def page_conflict():
    return shell(_compress_filled_body(), "压缩", dock=_dock_wait(), overlay=_conflict())


def page_pw_add():
    return shell(_vault_page(), "密码库", overlay=_pw_add())


def page_pw_pick():
    return shell(_extract_page(), "解压", overlay=_pw_pick())


def page_pw_pick_empty():
    return shell(_extract_page(), "解压", overlay=_pw_pick_empty())


def page_drop():
    return shell(_compress_filled_body(), "压缩", overlay=_drop())


def page_toast_ok():
    return shell(_extract_page(), "解压", overlay=_toast("操作完成 · 密码已存入常用库"))


def page_toast_err():
    return shell(_compress_body(
        f"""<div class="pdrop"><div class="plate">{IC['upload']}</div>
        <div class="t">拖放文件或文件夹到这里</div>
        <div class="s">Ctrl+O 添加文件 · Ctrl+Shift+O 添加文件夹</div>
        <div class="btn" style="margin-top:16px">选择文件</div></div>""",
        "LZ4", "—", 0, "归档.csa", "自研容器 · 分块并行 · 可选校验",
        "选好文件后显示预计大小与耗时"), "压缩", overlay=_toast("请先添加输入文件", True))


def page_light():
    return shell(_compress_filled_body(), "压缩", extra_class="light")


def page_more():
    return shell(_compress_filled_body(), active="更多", overlay=_more_menu())


# ---------------------------------------------------------------------------
# 组装
# ---------------------------------------------------------------------------

SCREENS = {
    "compress": page_compress_empty,
    "compress2": page_compress_filled,
    "extract0": page_extract_empty,
    "extract": page_extract,
    "vault": page_vault,
    "actions": page_actions,
    "engine": page_engine,
    "integrate": page_integrate,
    "about": page_about,
    "light": page_light,
    "more": page_more,
    "drop": page_drop,
    "toast_ok": page_toast_ok,
    "toast_err": page_toast_err,
    "pick_files": page_pick_files,
    "pick_folder": page_pick_folder,
    "pick_new": page_pick_new,
    "conflict": page_conflict,
    "pw_add": page_pw_add,
    "pw_pick": page_pw_pick,
    "pw_pick_empty": page_pw_pick_empty,
    "task_run": lambda: task_window("run"),
    "task_done": lambda: task_window("done"),
    "task_fail": lambda: task_window("fail"),
}


def single(key):
    return f"""<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8">
<style>{CSS}</style></head><body>{SCREENS[key]()}</body></html>"""


def preview():
    nav = "".join(f'<a href="#s-{k}">{label}</a>' for k, label in NAV)
    secs = "".join(
        f'<section id="s-{k}"><div class="cap">{label}</div>{SCREENS[k]()}</section>'
        for k, label in NAV
    )
    return f"""<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8">
<title>MioCompression · 全界面预览</title>
<style>{CSS}
body {{ background:#07080B; }}
.top {{ padding:20px 24px 0; }}
.top h1 {{ margin:0; font-size:15px; font-weight:600; color:#E6EAF2; }}
.top p {{ margin:6px 0 0; font-size:12px; color:#6F7686; }}
.nav {{ position:sticky; top:0; z-index:9; display:flex; gap:6px; flex-wrap:wrap;
        padding:12px 24px; background:rgba(7,8,11,.94); border-bottom:1px solid #1B1E27; }}
.nav a {{ height:26px; padding:0 10px; border-radius:7px; border:1px solid #242833; background:#12151C;
          color:#9BA1B0; font-size:12px; text-decoration:none; display:inline-flex; align-items:center; }}
.nav a:hover {{ border-color:#3B8DFF; color:#EAF2FF; background:#16233A; }}
.stage {{ padding:20px 24px 60px; }}
section {{ width:1180px; margin:0 0 30px; }}
.cap {{ font-size:12px; color:#7D8296; margin:0 0 8px 2px; letter-spacing:.5px; }}
</style></head><body>
<div class="top"><h1>MioCompression · 界面预览</h1>
<p>{len(NAV)} 屏，全部按 1180×820 逻辑像素、1:1 排版。滚动查看，或点上面的标签跳转。</p></div>
<div class="nav">{nav}</div>
<div class="stage">{secs}</div>
</body></html>"""


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "preview"
    if mode == "preview":
        open("design/preview.html", "w", encoding="utf-8").write(preview())
        print("preview.html")
    else:
        key = sys.argv[2]
        open("design/_shot.html", "w", encoding="utf-8").write(single(key))
        print("shot", key)
