declare module "*.css" {
  const text: string;
  export default text;
}

interface Element {
  /** Firefox. Chromium has `chrome.dom.openOrClosedShadowRoot`. */
  readonly openOrClosedShadowRoot?: ShadowRoot | null;
}

interface IntersectionObserverEntry {
  /** Chromium, with `trackVisibility`. */
  readonly isVisible?: boolean;
}
