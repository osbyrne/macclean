import * as stylex from "@stylexjs/stylex";

const mobile = "@media (max-width: 680px)";
const dark = "@media (prefers-color-scheme: dark)";

const flatten = stylex.keyframes({
  from: {
    transform:
      "translateY(-28px) perspective(1350px) rotateX(20deg) scale(0.96)",
  },
  to: { transform: "none" },
});
const motion = "@media (prefers-reduced-motion: no-preference)";

export const styles = stylex.create({
  page: { colorScheme: "light dark" },
  body: {
    margin: "0",
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    fontFamily:
      '-apple-system, BlinkMacSystemFont, "Helvetica Neue", Arial, sans-serif',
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
    height: "1040px",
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
    maxWidth: "1120px",
    padding: {
      default: "24px",
      [mobile]: "18px",
    },
    margin: "auto",
    justifyContent: "space-between",
    boxSizing: "border-box",
  },
  footer: {
    display: "flex",
    alignItems: "center",
    maxWidth: "1120px",
    padding: "24px",
    margin: "auto",
    justifyContent: "space-between",
    gap: "26px",
    fontSize: "14px",
    fontWeight: 500,
    boxSizing: "border-box",
  },
  nav: {
    display: "flex",
    alignItems: "center",
    gap: {
      default: "26px",
      [mobile]: "13px",
    },
    fontSize: "14px",
    fontWeight: 500,
  },
  brand: {
    display: "flex",
    alignItems: "center",
    fontWeight: 700,
    fontSize: "21px",
    letterSpacing: "-0.9px",
    gap: "9px",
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
    gap: "10px",
    fontWeight: 550,
    alignSelf: "stretch",
    "::before": {
      width: "6px",
      height: "6px",
      borderStyle: "solid",
      borderColor: "#ccc",
      borderWidth: "2px 2px 0 0",
      transform: {
        default: "rotate(45deg)",
        ':is([aria-expanded="true"])': "rotate(135deg)",
      },
      boxSizing: "border-box",
      content: '""',
    },
  },
  icon: {
    width: "37px",
    borderRadius: "10px",
    boxShadow: "0 3px 7px #20235222",
    boxSizing: "border-box",
  },
  navLink: {
    textDecoration: {
      default: "none",
      ":hover": "underline",
    },
  },
  hero: {
    textAlign: "center",
    padding: {
      default: "54px 15px 48px",
      [mobile]: "30px 15px 48px",
    },
  },
  title: {
    fontSize: "clamp(46px, 7vw, 94px)",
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
  download: {
    display: "inline-flex",
    alignItems: "center",
    gap: "10px",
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
    padding: "16px 27px",
    borderRadius: "40px",
    fontWeight: 550,
    boxShadow: "0 6px 16px #23215530, inset 0 1px 2px #ffffff55",
  },
  downloadIcon: {
    display: {
      default: "block",
      ":is([hidden])": "none",
    },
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
  platforms: {
    marginTop: "12px",
    textAlign: "center",
  },
  platformsToggle: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    cursor: "pointer",
    listStyle: "none",
    fontSize: "13px",
    fontWeight: 500,
    color: {
      default: "#484958",
      [dark]: "#c6c9e2",
      ":hover": {
        default: "#141420",
        [dark]: "#ffffff",
      },
    },
    padding: "4px 10px",
    borderRadius: "999px",
    userSelect: "none",
    "::-webkit-details-marker": {
      display: "none",
    },
    "::after": {
      content: '""',
      width: "5px",
      height: "5px",
      borderStyle: "solid",
      borderColor: "currentColor",
      borderWidth: "0 1.5px 1.5px 0",
      transform: {
        default: "translateY(-1px) rotate(45deg)",
        [stylex.when.ancestor(":is([open])")]:
          "translateY(1px) rotate(-135deg)",
      },
      transition: "transform 150ms ease",
      boxSizing: "border-box",
    },
  },
  platformList: {
    display: "flex",
    flexWrap: "wrap",
    justifyContent: "center",
    gap: "8px",
    marginTop: "12px",
    maxWidth: "560px",
    marginInline: "auto",
  },
  platformOption: {
    display: {
      default: "inline-flex",
      ":is([hidden])": "none",
    },
    alignItems: "center",
    gap: "7px",
    padding: "8px 14px",
    borderRadius: "999px",
    fontSize: "13px",
    fontWeight: 550,
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    backgroundColor: {
      default: "#ffffffc4",
      [dark]: "#ffffff14",
      ":hover": {
        default: "#ffffff",
        [dark]: "#ffffff24",
      },
    },
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: {
      default: "#1414201a",
      [dark]: "#ffffff22",
      ":hover": {
        default: "#14142030",
        [dark]: "#ffffff3d",
      },
    },
    boxShadow: {
      default: "0 2px 8px #23215510",
      [dark]: "none",
    },
    backdropFilter: "blur(8px)",
    boxSizing: "border-box",
  },
  platformIcon: {
    display: "block",
    flexShrink: 0,
    opacity: 0.85,
  },
  platformHint: {
    fontSize: "11px",
    fontWeight: 500,
    color: {
      default: "#5d5e74",
      [dark]: "#b2b6d4",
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
    boxShadow:
      "0 32px 65px -14px #14123d77, 0 0 0 1px #0006, inset 0 1px #ffffff45",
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
  faq: {
    maxWidth: "680px",
    margin: "110px auto",
    padding: "0 22px",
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
    cursor: "pointer",
    listStyle: "none",
    fontWeight: 550,
    color: {
      default: "#141420",
      [dark]: "#f6f7ff",
    },
    "::after": {
      content: {
        default: '"+"',
        [stylex.when.ancestor(":is([open])")]: '"\u2212"',
      },
      float: "right",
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
