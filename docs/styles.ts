import * as stylex from "@stylexjs/stylex";

const mobile = "@media (max-width: 680px)";
const narrow = "@media (max-width: 380px)";
const dark = "@media (prefers-color-scheme: dark)";

const flatten = stylex.keyframes({
  from: {
    transform: "translateY(-28px) perspective(1350px) rotateX(20deg) scale(0.96)",
  },
  to: { transform: "none" },
});
const motion = "@media (prefers-reduced-motion: no-preference)";

export const styles = stylex.create({
  page: {
    colorScheme: "light dark",
    overflowX: "clip",
  },
  body: {
    margin: "0",
    overflowX: "clip",
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    fontFamily: '-apple-system, BlinkMacSystemFont, "Helvetica Neue", Arial, sans-serif',
    fontSize: "16px",
    backgroundImage: {
      default: "linear-gradient(white 920px, #fafafd)",
      [dark]: "linear-gradient(#0b0c16 920px, #10111e)",
    },
    isolation: "isolate",
  },
  sky: {
    position: "absolute",
    inset: "0 0 auto",
    height: "1080px",
    zIndex: -1,
    backgroundImage: {
      default: `linear-gradient(transparent 65%, white),
      radial-gradient(ellipse 75% 48% at 108% 89%, #4332ce 15%, #8263ff 55%, #eacaff 78%, transparent 79%),
      radial-gradient(ellipse 95% 56% at -15% 92%, #2839bd, #576bff 60%, #9dcaff 82%, #e2fdff 90%, transparent 91%),
      radial-gradient(ellipse 77% 55% at 95% 75%, #8963f7 50%, #ffbccc 75%, #ffe4cd 85%, transparent 86%),
      radial-gradient(ellipse at 48% 8%, #fff 6%, #f3f5ff 32%, #bad4ff 60%, #779aff)`,
      [dark]: `linear-gradient(transparent 65%, #0b0c16),
      radial-gradient(ellipse 48% 26% at 50% 40%, #0b0c16aa 28%, transparent 100%),
      radial-gradient(ellipse 75% 48% at 108% 89%, #191053 15%, #502fc2 55%, #c783ff 78%, transparent 79%),
      radial-gradient(ellipse 95% 56% at -15% 92%, #101346, #2038ad 60%, #4185ec 82%, #88cfff 90%, transparent 91%),
      radial-gradient(ellipse 77% 55% at 95% 75%, #4920ac 50%, #903976 75%, #dc7969 85%, transparent 86%),
      radial-gradient(ellipse at 48% 8%, #0b0c16 6%, #13152c 32%, #283063 60%, #4449ae)`,
    },
    boxSizing: "border-box",
    pointerEvents: "none",
  },
  link: {
    textDecoration: "none",
    color: "inherit",
  },
  header: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap",
    gap: {
      default: "16px",
      [mobile]: "10px 12px",
    },
    maxWidth: "1120px",
    padding: {
      default: "24px",
      [mobile]: "16px",
      [narrow]: "14px",
    },
    margin: "auto",
    justifyContent: "space-between",
    boxSizing: "border-box",
  },
  footer: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap",
    maxWidth: "1120px",
    padding: {
      default: "24px",
      [mobile]: "20px 16px 32px",
    },
    margin: "auto",
    justifyContent: {
      default: "space-between",
      [mobile]: "center",
    },
    gap: {
      default: "16px 26px",
      [mobile]: "12px 18px",
    },
    fontSize: "14px",
    fontWeight: 500,
    boxSizing: "border-box",
  },
  credit: {
    display: "inline-flex",
    alignItems: "center",
    flexWrap: "wrap",
    justifyContent: "center",
    gap: "6px",
    fontWeight: 450,
    color: {
      default: "#5b5c74",
      [dark]: "#a6abcb",
    },
  },
  authorPill: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    padding: "3px 9px 3px 3px",
    borderRadius: "999px",
    fontWeight: 550,
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    backgroundColor: {
      default: "#f1f2f9",
      [dark]: "#1b1e33",
      ":hover": {
        default: "#e5e7f4",
        [dark]: "#262a45",
      },
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#1a1c3814",
      [dark]: "#ffffff18",
    },
    boxSizing: "border-box",
  },
  authorAvatar: {
    width: "20px",
    height: "20px",
    borderRadius: "50%",
    objectFit: "cover",
    display: "block",
    flexShrink: 0,
  },
  nav: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap",
    gap: {
      default: "26px",
      [mobile]: "14px",
      [narrow]: "10px",
    },
    fontSize: {
      default: "14px",
      [mobile]: "13px",
    },
    fontWeight: 500,
  },
  brand: {
    display: "flex",
    alignItems: "center",
    flexShrink: 0,
    fontWeight: 700,
    fontSize: {
      default: "21px",
      [mobile]: "18px",
      [narrow]: "17px",
    },
    letterSpacing: "-0.9px",
    gap: {
      default: "9px",
      [mobile]: "8px",
      [narrow]: "7px",
    },
  },
  bar: {
    display: "flex",
    alignItems: "center",
    padding: {
      default: "18px 22px",
      [mobile]: "16px",
    },
    gap: {
      default: "20px",
      [mobile]: "8px",
    },
    fontWeight: 600,
    backgroundColor: "#ffffff06",
  },
  file: {
    height: "36px",
    backgroundColor: {
      default: "#303033",
      ":hover": "#464649",
    },
    color: "#ddd",
    fontSize: "13px",
    paddingInlineStart: {
      default: "74px",
      [mobile]: "35px",
    },
    paddingInlineEnd: "16px",
    opacity: {
      default: null,
      ":has(input:checked:disabled)": 0.5,
    },
    textDecoration: {
      default: null,
      ":has(input:checked:disabled)": "line-through",
    },
  },
  bottom: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    flexWrap: "wrap",
    gap: "12px",
    padding: "18px 4px 2px",
    fontWeight: 550,
    fontSize: {
      default: null,
      [mobile]: "12px",
    },
  },
  toggle: {
    display: "flex",
    alignItems: "center",
    flexGrow: 1,
    minWidth: 0,
    gap: "10px",
    fontWeight: 550,
    alignSelf: "stretch",
    textAlign: "left",
    "::before": {
      width: "6px",
      height: "6px",
      borderStyle: "solid",
      borderColor: "#ccc",
      borderWidth: "2px 2px 0 0",
      flexShrink: 0,
      transform: {
        default: "rotate(45deg)",
        ':is([aria-expanded="true"])': "rotate(135deg)",
      },
      boxSizing: "border-box",
      content: '""',
    },
  },
  icon: {
    height: {
      default: "36px",
      [mobile]: "30px",
      [narrow]: "28px",
    },
    width: "auto",
    display: "block",
    filter: {
      default: "drop-shadow(0 3px 6px #20235228)",
      [dark]: "drop-shadow(0 3px 8px #00000055)",
    },
    boxSizing: "border-box",
  },
  navLink: {
    whiteSpace: "nowrap",
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  hero: {
    textAlign: "center",
    padding: {
      default: "48px 15px 46px",
      [mobile]: "28px 15px 42px",
    },
  },
  title: {
    fontSize: {
      default: "clamp(46px, 7vw, 94px)",
      [mobile]: "clamp(38px, 11.5vw, 52px)",
    },
    lineHeight: 0.96,
    letterSpacing: "-0.055em",
    margin: "0",
    fontWeight: 650,
  },
  intro: {
    fontSize: "clamp(16px, 1.55vw, 21px)",
    lineHeight: 1.45,
    letterSpacing: "-0.025em",
    color: {
      default: "#484958",
      [dark]: "#c6c9e2",
    },
    margin: "23px auto 26px",
    maxWidth: {
      default: null,
      [mobile]: "345px",
    },
    boxSizing: "border-box",
  },
  heroActions: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
  },
  heroIcon: {
    display: {
      default: "block",
      ":is([hidden])": "none",
    },
    flexShrink: 0,
  },
  download: {
    display: {
      default: "inline-flex",
      ":is([hidden])": "none",
    },
    alignItems: "center",
    justifyContent: "center",
    gap: "10px",
    minHeight: "53px",
    maxWidth: "100%",
    backgroundImage: {
      default: "linear-gradient(#30303b,#111118)",
      [dark]: "linear-gradient(white,#e1e4ff)",
      ":hover": {
        default: "linear-gradient(black,black)",
        [dark]: "linear-gradient(white,white)",
      },
    },
    color: {
      default: "white",
      [dark]: "#121326",
    },
    padding: "14px 27px",
    borderRadius: "40px",
    fontWeight: 550,
    textAlign: "center",
    boxShadow: "0 6px 16px #23215530, inset 0 1px 2px #ffffff55",
    boxSizing: "border-box",
  },
  heroCommand: {
    display: {
      default: "inline-flex",
      ":is([hidden])": "none",
    },
    alignItems: "center",
    gap: {
      default: "12px",
      [mobile]: "8px",
    },
    minHeight: "53px",
    maxWidth: "min(100%, 480px)",
    backgroundImage: {
      default: "linear-gradient(#262632,#12121a)",
      [dark]: "linear-gradient(#1f2136,#161728)",
    },
    color: "#f4f6ff",
    padding: {
      default: "7px 8px 7px 18px",
      [mobile]: "6px 6px 6px 12px",
    },
    borderRadius: "40px",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#3a3a4a",
      [dark]: "#393d63",
    },
    boxShadow: "0 6px 16px #23215530, inset 0 1px 1px #ffffff24",
    boxSizing: "border-box",
  },
  heroCode: {
    minWidth: 0,
    fontFamily:
      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
    fontSize: {
      default: "14px",
      [mobile]: "12px",
    },
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
  },
  copyPill: {
    backgroundColor: {
      default: "#ffffff20",
      ':is(:not([data-copied="true"]):hover)': "#ffffff33",
      ':is([data-copied="true"])': "#1d8a4e",
    },
    color: "white",
    padding: "8px 14px",
    borderRadius: "30px",
    fontSize: "13px",
    fontWeight: 550,
    flexShrink: 0,
  },
  version: {
    display: "block",
    marginTop: "13px",
    color: {
      default: "#53536a",
      [dark]: "#c6c9e2",
    },
    fontSize: "13px",
  },
  nixAppStoreGroup: {
    display: {
      default: "flex",
      ":is([hidden])": "none",
    },
    flexDirection: "column",
    alignItems: "center",
    marginTop: "10px",
    gap: "6px",
  },
  nixAppStoreButton: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    gap: "9px",
    minHeight: "46px",
    maxWidth: "100%",
    padding: "11px 22px",
    borderRadius: "40px",
    fontSize: "15px",
    fontWeight: 550,
    textAlign: "center",
    backgroundColor: {
      default: "#ffffffcc",
      [dark]: "#1b1d33cc",
      ":hover": {
        default: "#ffffff",
        [dark]: "#252845",
      },
    },
    color: {
      default: "#181929",
      [dark]: "#f2f4ff",
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#1a1c381a",
      [dark]: "#ffffff24",
    },
    boxShadow: {
      default: "0 4px 12px #1c1d4514",
      [dark]: "0 4px 14px #00000044",
    },
    boxSizing: "border-box",
  },
  nixAppStoreSubtext: {
    fontSize: "13px",
    fontWeight: 500,
    color: {
      default: "#464866",
      [dark]: "#c4c9eb",
      ":hover": {
        default: "#141420",
        [dark]: "#ffffff",
      },
    },
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  allDownloadsLink: {
    marginTop: "10px",
    fontSize: "13px",
    fontWeight: 500,
    color: {
      default: "#464866",
      [dark]: "#c4c9eb",
      ":hover": {
        default: "#141420",
        [dark]: "#ffffff",
      },
    },
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  window: {
    transformOrigin: "center 75%",
    animationName: {
      default: "none",
      [motion]: { "@supports (animation-timeline: scroll())": flatten },
    },
    animationTimeline: "scroll(root block)",
    animationRangeEnd: "min(32vh, 320px)",
    animationTimingFunction: "linear",
    animationFillMode: "both",

    width: "min(900px, 92%)",
    margin: "auto",
    color: "white",
    backgroundColor: "#242426",
    borderRadius: "20px",
    boxShadow: "0 32px 65px -14px #14123d77, 0 0 0 1px #0006, inset 0 1px #ffffff45",
    overflow: "hidden",
    fontSize: "14px",
    boxSizing: "border-box",
    colorScheme: "dark",
  },
  lights: {
    backgroundColor: "#ff6059",
    borderRadius: "50%",
    width: "12px",
    height: "12px",
    boxShadow: "20px 0 #ffbc30, 40px 0 #29c840",
    marginRight: "42px",
    boxSizing: "border-box",
  },
  workspace: {
    display: "flex",
  },
  aside: {
    padding: "19px",
    width: "22%",
    backgroundColor: "#ffffff06",
    color: "#aaaab1",
    fontSize: "12px",
    display: {
      default: null,
      [mobile]: "none",
    },
    boxSizing: "border-box",
  },
  path: {
    display: "block",
    margin: "12px 0 28px",
    color: "white",
    fontSize: "14px",
  },
  ages: {
    display: "grid",
    gridTemplateColumns: "1fr auto",
    lineHeight: 2.4,
    color: "#eee",
    fontSize: "13px",
  },
  age: {
    margin: "0",
  },
  panel: {
    flexGrow: 1,
    minWidth: 0,
    padding: {
      default: "16px",
      [mobile]: "9px",
    },
  },
  row: {
    display: "flex",
    alignItems: "center",
    gap: "10px",
    boxSizing: "border-box",
    borderBottomWidth: 1,
    borderBottomStyle: "solid",
    borderBottomColor: "#ffffff0f",
    cursor: "pointer",
  },
  root: {
    borderRadius: "13px 13px 0 0",
    fontWeight: 600,
    padding: "0 16px",
    height: "43px",
    backgroundColor: "#39393c",
  },
  count: {
    backgroundColor: "#ffffff20",
    padding: "2px 6px",
    borderRadius: "9px",
    fontSize: "11px",
  },
  repos: {
    borderRadius: "0 0 13px 13px",
    overflow: "hidden",
  },
  repo: {
    height: "43px",
    backgroundColor: {
      default: "#39393c",
      ":hover": "#464649",
    },
    paddingInlineStart: {
      default: "34px",
      [mobile]: "21px",
    },
    paddingInlineEnd: "16px",
    opacity: {
      default: null,
      ":has(input:checked:disabled)": 0.5,
    },
    textDecoration: {
      default: null,
      ":has(input:checked:disabled)": "line-through",
    },
  },
  check: {
    margin: "0",
    width: "16px",
    height: "16px",
    flexShrink: 0,
    accentColor: "#198cff",
    cursor: "pointer",
    boxSizing: "border-box",
  },
  button: {
    color: "inherit",
    fontFamily: "inherit",
    fontSize: "inherit",
    fontWeight: "inherit",
    backgroundColor: "transparent",
    borderStyle: "none",
    cursor: "pointer",
    padding: "0",
    opacity: {
      default: null,
      ":disabled": 0.5,
    },
  },
  folder: {
    display: "inline-block",
    flexShrink: 0,
    backgroundImage: "linear-gradient(#77d8ff, #2896ed)",
    width: "19px",
    height: "15px",
    clipPath: "polygon(0 0, 40% 0, 53% 18%, 100% 18%, 100% 100%, 0 100%)",
    borderRadius: "3px",
    boxSizing: "border-box",
  },
  pathFolder: {
    marginRight: "8px",
    verticalAlign: "middle",
    boxSizing: "border-box",
  },
  size: {
    marginLeft: "auto",
    flexShrink: 0,
    whiteSpace: "nowrap",
    fontSize: "13px",
    fontWeight: 500,
    color: "#d4d4da",
  },
  clean: {
    backgroundColor: "#0879ef",
    padding: "7px 12px",
    borderRadius: "9px",
    fontSize: "13px",
  },
  downloads: {
    width: "min(900px, 92%)",
    margin: {
      default: "104px auto 0",
      [mobile]: "76px auto 0",
    },
    boxSizing: "border-box",
  },
  downloadsHead: {
    textAlign: "center",
    marginBottom: "32px",
  },
  downloadsHeading: {
    margin: "0 0 10px",
  },
  downloadsSub: {
    margin: "0",
    fontSize: "15px",
    lineHeight: 1.5,
    color: {
      default: "#53536a",
      [dark]: "#b8bcd8",
    },
  },
  versionBadge: {
    display: "inline-block",
    marginLeft: "6px",
    padding: "2px 9px",
    borderRadius: "999px",
    fontSize: "12px",
    fontWeight: 600,
    backgroundColor: {
      default: "#ededf7",
      [dark]: "#23253c",
    },
    color: {
      default: "#2c2e48",
      [dark]: "#dfe2ff",
    },
  },
  downloadGrid: {
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(2, minmax(0, 1fr))",
      [mobile]: "minmax(0, 1fr)",
    },
    gap: "16px",
  },
  card: {
    display: "flex",
    flexDirection: "column",
    minWidth: 0,
    gap: "16px",
    padding: {
      default: "22px",
      [mobile]: "18px",
    },
    borderRadius: "18px",
    backgroundColor: {
      default: "#ffffff",
      [dark]: "#161828",
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#e4e5f0",
      [dark]: "#282b44",
      ':is([data-detected="true"])': {
        default: "#3568ff",
        [dark]: "#5c88ff",
      },
    },
    boxShadow: {
      default: "0 12px 30px -20px #16184426",
      [dark]: "0 14px 32px -18px #00000080",
      ':is([data-detected="true"])': {
        default: "0 14px 34px -18px #3568ff44, 0 0 0 1px #3568ff24",
        [dark]: "0 14px 36px -18px #4a7bff55, 0 0 0 1px #5c88ff33",
      },
    },
    boxSizing: "border-box",
  },
  cardHeader: {
    display: "flex",
    alignItems: "flex-start",
    justifyContent: "space-between",
    minWidth: 0,
    gap: "12px",
  },
  cardTitleGroup: {
    display: "flex",
    alignItems: "center",
    minWidth: 0,
    gap: "12px",
  },
  cardText: {
    minWidth: 0,
  },
  cardIcon: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: "40px",
    height: "40px",
    borderRadius: "12px",
    backgroundColor: {
      default: "#f2f3fa",
      [dark]: "#22253c",
    },
    color: {
      default: "#181929",
      [dark]: "#eef0ff",
    },
    flexShrink: 0,
  },
  cardTitle: {
    margin: "0",
    fontSize: "17px",
    fontWeight: 650,
    letterSpacing: "-0.02em",
  },
  cardMeta: {
    margin: "2px 0 0",
    fontSize: "13px",
    color: {
      default: "#5b5c74",
      [dark]: "#a6abcb",
    },
  },
  detectedBadge: {
    display: {
      default: "inline-flex",
      ":is([hidden])": "none",
    },
    alignItems: "center",
    padding: "4px 9px",
    borderRadius: "999px",
    fontSize: "11px",
    fontWeight: 650,
    letterSpacing: "0.01em",
    backgroundColor: {
      default: "#e8f0ff",
      [dark]: "#233669",
    },
    color: {
      default: "#1b54e8",
      [dark]: "#9cc0ff",
    },
    flexShrink: 0,
  },
  flakeBadge: {
    display: "inline-flex",
    alignItems: "center",
    padding: "4px 9px",
    borderRadius: "999px",
    fontSize: "11px",
    fontWeight: 600,
    backgroundColor: {
      default: "#f1f2f9",
      [dark]: "#23253c",
    },
    color: {
      default: "#53556f",
      [dark]: "#b6bbe0",
    },
    flexShrink: 0,
  },
  commandBox: {
    display: "flex",
    alignItems: "center",
    minWidth: 0,
    maxWidth: "100%",
    gap: "8px",
    padding: "8px 8px 8px 12px",
    borderRadius: "11px",
    backgroundColor: {
      default: "#f4f5fb",
      [dark]: "#0e101c",
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#e2e4f0",
      [dark]: "#262942",
    },
    boxSizing: "border-box",
  },
  commandCode: {
    flexGrow: 1,
    minWidth: 0,
    fontFamily:
      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace',
    fontSize: "12px",
    color: {
      default: "#1c1e30",
      [dark]: "#e4e7ff",
    },
    overflowX: "auto",
    whiteSpace: "nowrap",
  },
  copyButton: {
    padding: "5px 10px",
    borderRadius: "7px",
    fontSize: "12px",
    fontWeight: 600,
    backgroundColor: {
      default: "#ffffff",
      [dark]: "#22253c",
      ':is(:not([data-copied="true"]):hover)': {
        default: "#e8eaf6",
        [dark]: "#2e3252",
      },
      ':is([data-copied="true"])': {
        default: "#1a844a",
        [dark]: "#1f9454",
      },
    },
    color: {
      default: "#25273e",
      [dark]: "#e5e8ff",
      ':is([data-copied="true"])': "#ffffff",
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#dadce9",
      [dark]: "#34385a",
      ':is([data-copied="true"])': "transparent",
    },
    flexShrink: 0,
  },
  cardActions: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap",
    gap: "12px",
    marginTop: "auto",
  },
  cardChecksums: {
    display: {
      default: "none",
      ":has(> :not([hidden]))": "flex",
    },
    alignItems: "center",
    flexWrap: "wrap",
    gap: "8px 14px",
    flexBasis: "100%",
  },
  cardButton: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    maxWidth: "100%",
    padding: "10px 16px",
    borderRadius: "11px",
    fontSize: "14px",
    fontWeight: 550,
    backgroundImage: {
      default: "linear-gradient(#2d2d39,#14141c)",
      [dark]: "linear-gradient(#ffffff,#e1e4ff)",
      ":hover": {
        default: "linear-gradient(#000000,#000000)",
        [dark]: "linear-gradient(#ffffff,#ffffff)",
      },
    },
    color: {
      default: "#ffffff",
      [dark]: "#121326",
    },
    boxShadow: "0 4px 12px #1c1d4520",
    boxSizing: "border-box",
  },
  cardButtonSecondary: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    maxWidth: "100%",
    padding: "10px 16px",
    borderRadius: "11px",
    fontSize: "14px",
    fontWeight: 550,
    backgroundColor: {
      default: "#f1f2f9",
      [dark]: "#242740",
      ":hover": {
        default: "#e5e7f4",
        [dark]: "#303456",
      },
    },
    color: {
      default: "#181929",
      [dark]: "#eef0ff",
    },
    boxSizing: "border-box",
  },
  checksumLink: {
    display: {
      default: "inline-flex",
      ":is([hidden])": "none",
    },
    alignItems: "center",
    fontSize: "13px",
    fontWeight: 500,
    color: {
      default: "#5b5c74",
      [dark]: "#a6abcb",
      ":hover": {
        default: "#141420",
        [dark]: "#ffffff",
      },
    },
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  downloadsFoot: {
    margin: "22px 0 0",
    textAlign: "center",
    fontSize: "13px",
    color: {
      default: "#5c5d75",
      [dark]: "#9fa4c4",
    },
  },
  inlineLink: {
    fontWeight: 550,
    color: {
      default: "#252742",
      [dark]: "#dfe3ff",
    },
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  faq: {
    maxWidth: "680px",
    margin: {
      default: "104px auto",
      [mobile]: "72px auto",
    },
    padding: {
      default: "0 22px",
      [mobile]: "0 18px",
    },
    lineHeight: 1.6,
    color: {
      default: "#53536a",
      [dark]: "#c6c9e2",
    },
    boxSizing: "border-box",
  },
  heading: {
    fontSize: "clamp(30px, 5vw, 46px)",
    letterSpacing: "-0.06em",
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
  },
  details: {
    borderBottomWidth: 1,
    borderBottomStyle: "solid",
    borderBottomColor: {
      default: "#dedee6",
      [dark]: "#303247",
    },
    padding: "18px 0",
  },
  summary: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "16px",
    cursor: "pointer",
    listStyle: "none",
    fontWeight: 550,
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    "::-webkit-details-marker": {
      display: "none",
    },
    "::after": {
      content: {
        default: '"+"',
        [stylex.when.ancestor(":is([open])")]: '"\u2212"',
      },
      flexShrink: 0,
    },
    marginBottom: {
      default: 0,
      [stylex.when.ancestor(":is([open])")]: "10px",
    },
  },
  lineBreak: {
    display: {
      default: null,
      [mobile]: "none",
    },
  },
});
export const marker = stylex.defaultMarker();
