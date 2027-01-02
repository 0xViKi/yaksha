import { type ReactNode, useLayoutEffect, useRef, useState } from "react";

import { CloseButton, useWindowSize } from "../frame";
import { Mark, Wordmark } from "../Mark";
import { Panel } from "../ui";

/** The space around the box for its shadow, on all sides together. In rem, like the widths. */
const AROUND = 3;
const WIDTH = { small: 24, quick: 29, wide: 41 };
/** The lines above and below, in pixels. */
const EDGE = 2;

/** One glass box on the user's desktop. Used whenever the vault is not open. */
export function Scene(
  { title, icon, guardian, quick, opening, failed, steps, children }: {
    title: string;
    icon?: ReactNode;
    /** The large guardian over a narrow box, for the lock screen. */
    guardian?: boolean;
    /** The box of the generator's own window. */
    quick?: boolean;
    opening?: boolean;
    failed?: boolean;
    steps?: ReactNode;
    children: ReactNode;
  },
) {
  const content = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<[number, number]>();
  const [hiding, setHiding] = useState(false);
  const width = guardian ? WIDTH.small : quick ? WIDTH.quick : WIDTH.wide;
  useLayoutEffect(() => {
    const element = content.current;
    if (!element) return;
    const measure = () => {
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      setSize([Math.ceil((width + AROUND) * rem), Math.ceil(element.offsetHeight + AROUND * rem) + EDGE]);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [width]);
  useWindowSize(size);

  /** The guardian doesn't look while a hidden password is typed. */
  const watch = () => requestAnimationFrame(() =>
    setHiding([...content.current?.querySelectorAll<HTMLInputElement>("input[type=password]") ?? []].some((input) => input.value)));
  return (
    <div className="scene">
      <Panel as="main" className={`box ${guardian ? "narrow" : quick ? "quick-box" : ""} ${failed ? "failed" : ""} ${opening ? "leaving" : ""}`}>
        <div ref={content} className={`box-content ${hiding && !opening ? "hiding" : ""}`} onInput={watch} onClick={watch}>
          <div className="box-bar" data-tauri-drag-region="deep">{!guardian && <><Mark size={44} /><Wordmark /></>}<span /><CloseButton name={quick ? "Close" : undefined} /></div>
          {guardian && <div className="brand" data-tauri-drag-region="deep"><Mark size={148} open={opening} /><Wordmark /></div>}
          {steps}
          <h1>{icon}{title}</h1>
          {children}
        </div>
      </Panel>
    </div>
  );
}
