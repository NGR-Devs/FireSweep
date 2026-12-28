import React, { createContext, useCallback, useContext, useEffect, useRef } from "react";

interface SpotlightRegistry {
  register: (el: HTMLElement) => () => void;
}

const SpotlightContext = createContext<SpotlightRegistry>({
  register: () => () => {},
});

export function useSpotlightRef() {
  const { register } = useContext(SpotlightContext);
  const cleanupRef = useRef<(() => void) | null>(null);

  return useCallback(
    (node: HTMLElement | null) => {
      if (cleanupRef.current) {
        cleanupRef.current();
        cleanupRef.current = null;
      }
      if (node) {
        cleanupRef.current = register(node);
      }
    },
    [register],
  );
}

export const SpotlightProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const elementsRef = useRef<Set<HTMLElement>>(new Set());
  const pointerRef = useRef<{ x: number; y: number }>({ x: -9999, y: -9999 });
  const rafRef = useRef<number | null>(null);

  const register = useCallback((el: HTMLElement) => {
    elementsRef.current.add(el);
    return () => {
      elementsRef.current.delete(el);
    };
  }, []);

  useEffect(() => {
    const flush = () => {
      rafRef.current = null;
      const { x, y } = pointerRef.current;
      elementsRef.current.forEach((el) => {
        const rect = el.getBoundingClientRect();
        const pad = 220;
        if (
          x >= rect.left - pad &&
          x <= rect.right + pad &&
          y >= rect.top - pad &&
          y <= rect.bottom + pad
        ) {
          el.style.setProperty("--mouse-x", `${x - rect.left}px`);
          el.style.setProperty("--mouse-y", `${y - rect.top}px`);
        } else {
          el.style.setProperty("--mouse-x", "-999px");
          el.style.setProperty("--mouse-y", "-999px");
        }
      });
    };

    const handleMove = (ev: PointerEvent) => {
      pointerRef.current = { x: ev.clientX, y: ev.clientY };
      if (rafRef.current === null) {
        rafRef.current = window.requestAnimationFrame(flush);
      }
    };

    const handleLeave = () => {
      pointerRef.current = { x: -9999, y: -9999 };
      if (rafRef.current === null) {
        rafRef.current = window.requestAnimationFrame(flush);
      }
    };

    window.addEventListener("pointermove", handleMove, { passive: true });
    window.addEventListener("pointerleave", handleLeave, { passive: true });
    return () => {
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerleave", handleLeave);
      if (rafRef.current !== null) {
        window.cancelAnimationFrame(rafRef.current);
      }
    };
  }, []);

  return <SpotlightContext.Provider value={{ register }}>{children}</SpotlightContext.Provider>;
};
