// Line icons drawn in the manner of SF Symbols: 1.6 px strokes, round caps,
// on a 24 px grid. Size follows the font size of where they sit.
import type { SVGProps } from "react";

type P = SVGProps<SVGSVGElement>;

function Icon({ children, ...p }: P) {
  return (
    <svg viewBox="0 0 24 24" width="1em" height="1em" fill="none" stroke="currentColor" strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round" aria-hidden {...p}>
      {children}
    </svg>
  );
}

export const IconShare = (p: P) => (
  <Icon {...p}>
    <path d="M12 3.5v11M8.2 7.2 12 3.5l3.8 3.7" />
    <path d="M8.5 10H6.8A1.8 1.8 0 0 0 5 11.8v6.9a1.8 1.8 0 0 0 1.8 1.8h10.4a1.8 1.8 0 0 0 1.8-1.8v-6.9A1.8 1.8 0 0 0 17.2 10h-1.7" />
  </Icon>
);

export const IconSidebar = (p: P) => (
  <Icon {...p}>
    <rect x="3" y="4.5" width="18" height="15" rx="2.6" />
    <path d="M15 4.5v15M17.2 8h1.3M17.2 10.6h1.3" />
  </Icon>
);

export const IconGear = (p: P) => (
  <Icon {...p}>
    <circle cx="12" cy="12" r="2.9" />
    <path d="M19.4 13.3a7.7 7.7 0 0 0 0-2.6l2-1.5-2-3.4-2.3.9a7.5 7.5 0 0 0-2.2-1.3L14.5 3h-5l-.4 2.4a7.5 7.5 0 0 0-2.2 1.3l-2.3-.9-2 3.4 2 1.5a7.7 7.7 0 0 0 0 2.6l-2 1.5 2 3.4 2.3-.9a7.5 7.5 0 0 0 2.2 1.3l.4 2.4h5l.4-2.4a7.5 7.5 0 0 0 2.2-1.3l2.3.9 2-3.4z" />
  </Icon>
);

export const IconHeart = ({ filled, ...p }: P & { filled?: boolean }) => (
  <Icon {...p} fill={filled ? "currentColor" : "none"}>
    <path d="M12 20s-7.5-4.4-7.5-10A4.3 4.3 0 0 1 12 7.3 4.3 4.3 0 0 1 19.5 10c0 5.6-7.5 10-7.5 10z" />
  </Icon>
);

export const IconReject = (p: P) => (
  <Icon {...p}>
    <circle cx="12" cy="12" r="8.5" />
    <path d="m8.8 8.8 6.4 6.4M15.2 8.8l-6.4 6.4" />
  </Icon>
);

export const IconView = (p: P) => (
  <Icon {...p}>
    <rect x="3" y="5" width="18" height="14" rx="2.2" />
    <path d="M9 5v14M15 5v14M3 9.7h18M3 14.3h18" strokeWidth={1.2} />
  </Icon>
);

export const IconCamera = (p: P) => (
  <Icon {...p}>
    <path d="M4.8 7.5h2.8L9.2 5h5.6l1.6 2.5h2.8A1.8 1.8 0 0 1 21 9.3v8.9a1.8 1.8 0 0 1-1.8 1.8H4.8A1.8 1.8 0 0 1 3 18.2V9.3a1.8 1.8 0 0 1 1.8-1.8z" />
    <circle cx="12" cy="13.3" r="3.6" />
  </Icon>
);

export const IconChevron = (p: P) => (
  <Icon {...p}>
    <path d="m7 9.5 5 5 5-5" />
  </Icon>
);

export const IconCheck = (p: P) => (
  <Icon {...p}>
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  </Icon>
);

export const IconWarn = (p: P) => (
  <Icon {...p}>
    <path d="M10.4 4.6 2.9 17.8A1.8 1.8 0 0 0 4.5 20.5h15a1.8 1.8 0 0 0 1.6-2.7L13.6 4.6a1.8 1.8 0 0 0-3.2 0z" />
    <path d="M12 9.5v4.5M12 17.2v.1" />
  </Icon>
);

export const IconClose = (p: P) => (
  <Icon {...p}>
    <path d="m6.5 6.5 11 11M17.5 6.5l-11 11" />
  </Icon>
);

export const IconWifi = (p: P) => (
  <Icon {...p}>
    <path d="M2.8 9.2a13 13 0 0 1 18.4 0M5.9 12.4a8.6 8.6 0 0 1 12.2 0M9 15.6a4.2 4.2 0 0 1 6 0" />
    <circle cx="12" cy="18.6" r=".6" fill="currentColor" />
  </Icon>
);

export function Battery({ level }: { level: number }) {
  const w = Math.max(1.5, Math.min(14, (level / 100) * 14));
  const low = level < 20;
  return (
    <svg viewBox="0 0 26 12" width="1.65em" height="0.8em" aria-hidden>
      <rect x="0.75" y="0.75" width="21" height="10.5" rx="3" fill="none" stroke="currentColor" strokeOpacity={0.45} strokeWidth={1.2} />
      <rect x="23.2" y="4" width="1.8" height="4" rx="0.9" fill="currentColor" fillOpacity={0.45} />
      <rect x="2.5" y="2.5" width={w * 1.25} height="7" rx="1.6" fill={low ? "var(--red)" : "currentColor"} />
    </svg>
  );
}
