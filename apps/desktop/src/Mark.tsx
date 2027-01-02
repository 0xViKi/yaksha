import { type RefObject, useEffect, useRef } from "react";

import word from "../../../assets/brand/logo/svg/wordmark-on-dark.svg";

/** Lets eyes follow the pointer, at most this far in the units of their picture. */
export function useGaze(eyes: RefObject<SVGGElement | null>, across: number, down: number) {
  useEffect(() => {
    const look = (event: PointerEvent) => {
      const element = eyes.current;
      if (!element || document.documentElement.classList.contains("still")) return;
      const box = element.ownerSVGElement?.getBoundingClientRect();
      if (!box) return;
      const toward = (distance: number, most: number) => Math.max(-most, Math.min(most, distance / 45));
      const x = toward(event.clientX - box.left - box.width / 2, across);
      const y = toward(event.clientY - box.top - box.height / 2, down);
      element.style.transform = `translate(${x}px, ${y}px)`;
    };
    const ahead = () => {
      if (eyes.current) eyes.current.style.transform = "";
    };
    window.addEventListener("pointermove", look, { passive: true });
    document.addEventListener("pointerleave", ahead);
    return () => {
      window.removeEventListener("pointermove", look);
      document.removeEventListener("pointerleave", ahead);
    };
  }, [eyes, across, down]);
}

/** The guardian. Its eyes follow the pointer. They close, narrow or light up by the classes around it. */
export function Mark({ size, open }: { size: number; open?: boolean }) {
  const eyes = useRef<SVGGElement>(null);
  useGaze(eyes, 5, 3);
  return (
    <svg className={`mark ${open ? "open" : ""}`} viewBox="-4 -6 208 204" width={size} height={size} aria-hidden>
      <path className="outline" d="M96 131H46L38 112 24 92 28 76 86 84 96 93.3ZM104 93.3 114 84 172 76 176 92 162 112 154 131H104Z" />
      <path className="outline left" d="M70 77 36 69 26 38 38 10 49 36 66 50Z" />
      <path className="outline right" d="M130 77 134 50 151 36 162 10 174 38 164 69Z" />
      <path className="outline far-left" d="M27 76 8 52 10 30 22 48Z" />
      <path className="outline far-right" d="M173 76 178 48 190 30 192 52Z" />
      <g className="crown">
        <path className="outline" d="M100 0 119 36 113 63 100 79 87 63 81 36Z" />
        <path className="jewel" d="M100 30 92 46 100 60 108 46Z" />
      </g>
      <g ref={eyes} className="gaze"><path className="eyes" d="M40 90 88 103 81 119 55 114ZM160 90 145 114 119 119 112 103Z" /></g>
      <path className="water" d="M8.8 139H132L127.2 147H4ZM146.8 139H192L187.2 147H142ZM88.2 155H176L171.8 162H84ZM32.2 155H74L69.8 162H28ZM49.6 170H128L124.4 176H46ZM139.6 170H152L148.4 176H136ZM81 184H116L113 189H78Z" />
    </svg>
  );
}

export const Wordmark = () => <img className="wordmark" src={word} alt="Yaksha" height={22} />;
