import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

/** A box of the given aspect ratio, as large as fits, centred. Overlays
 * placed inside line up with the picture exactly. */
export function Fit({ aspect, children, className = "" }: { aspect: number; children: ReactNode; className?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const W = el.clientWidth;
      const H = el.clientHeight;
      const a = aspect > 0 ? aspect : 1.5;
      const w = Math.min(W, H * a);
      setSize({ w: Math.floor(w), h: Math.floor(w / a) });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [aspect]);
  return (
    <div className={`fit-wrap ${className}`} ref={ref}>
      <div className="fit" style={{ width: size.w, height: size.h }}>
        {children}
      </div>
    </div>
  );
}

/** Where a pointer event falls inside an element, as fractions. */
export function fraction(e: { clientX: number; clientY: number; currentTarget: Element }): [number, number] {
  const r = e.currentTarget.getBoundingClientRect();
  return [Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), Math.min(1, Math.max(0, (e.clientY - r.top) / r.height))];
}
