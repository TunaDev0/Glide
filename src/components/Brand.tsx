export function BrandMark({ size = 22 }: { size?: number }) {
  // Two displays, one pointer: the product in a single-stroke glyph.
  return (
    <svg
      className="brand-mark"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.7}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <rect x="2.5" y="5" width="12" height="9" rx="2" />
      <path d="M6 17.5h5" />
      <path d="M8.5 14v3.5" />
      <rect x="15.5" y="9.5" width="6" height="7.5" rx="1.6" />
      <path d="M10.5 9.5h3.2" />
      <path d="m12.2 7.7 1.8 1.8-1.8 1.8" />
    </svg>
  );
}

export function Brand() {
  return (
    <div className="brand">
      <BrandMark />
      <span className="brand-name">Glide</span>
    </div>
  );
}
