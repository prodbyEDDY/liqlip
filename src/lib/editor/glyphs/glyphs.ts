// The editor's own glyphs (ARCHITECTURE §18.6): Heroicons has no rectangle, ellipse, marker or
// arrow tool, and Liquid Tools reused one icon for several tools (pen = marker, effect = lasso,
// text = "hamburger" — research П-7). Same format as `src/lib/heroicons/`: 24 × 24, outline,
// stroke 1.5, round caps and joins, `currentColor`. Every tool has its own shape.
// `help` is Heroicons `question-mark-circle` (MIT, Tailwind Labs); the rest are drawn for Liqlip.

export const GLYPHS = {
  select: '<path d="M5.5 3.5 18.5 13l-5.9.9 3.2 6.1-2.6 1.3-3.1-6.1-4.6 4z"/>',
  arrow: '<path d="M5 19 19 5M10 5h9v9"/>',
  line: '<path d="M5 19 19 5"/>',
  rect: '<rect x="3.75" y="5.75" width="16.5" height="12.5" rx="2"/>',
  ellipse: '<ellipse cx="12" cy="12" rx="8.25" ry="6.25"/>',
  pen: '<path d="M3.75 16.5c1.6-4.5 3.2-6.75 4.9-6.75 2.6 0 1.9 6 4.6 6 1.9 0 3.4-3.6 7-9.75"/>',
  marker: '<path d="m9.5 13.25 6.9-8a1.75 1.75 0 0 1 2.47-.18l1.06.92a1.75 1.75 0 0 1 .18 2.47l-6.9 8M9.5 13.25l3.71 3.2-1.6 1.05H8.25l1.25-4.25Z"/><path d="M3.75 20.75h16.5"/>',
  text: '<path d="M5.25 7.5V5.25h13.5V7.5M12 5.25v13.5M9.75 18.75h4.5"/>',
  counter: '<circle cx="12" cy="12" r="8.25"/><path d="m10.25 9.75 2-1.5v7.5"/>',
  redact: '<path d="M4.5 6.25h15M4.5 17.75h9"/><rect x="3.75" y="9.5" width="16.5" height="5" rx="1.25" fill="currentColor" stroke="none"/>',
  spotlight: '<rect x="3.75" y="4.75" width="16.5" height="14.5" rx="2.5"/><path d="M6.25 4.75h11.5a2.5 2.5 0 0 1 2.5 2.5v9.5a2.5 2.5 0 0 1-2.5 2.5H6.25a2.5 2.5 0 0 1-2.5-2.5v-9.5a2.5 2.5 0 0 1 2.5-2.5ZM12 7.75a4.25 4.25 0 1 0 0 8.5 4.25 4.25 0 0 0 0-8.5Z" fill="currentColor" fill-opacity=".32" fill-rule="evenodd" stroke="none"/><circle cx="12" cy="12" r="4.25"/>',
  crop: '<path d="M6.75 3v14.25H21M3 6.75h14.25V21"/>',
  eyedropper:
    '<path d="m14.25 5.25 1.5-1.5a2.12 2.12 0 0 1 3 3l-1.5 1.5M12.75 6.75l4.5 4.5M15.75 9.75 7.5 18l-3 1.5 1.5-3 8.25-8.25"/>',
  undo: '<path d="M9 15 3 9m0 0 6-6M3 9h12a6 6 0 0 1 0 12h-3"/>',
  redo: '<path d="m15 15 6-6m0 0-6-6m6 6H9a6 6 0 0 0 0 12h3"/>',
  arrowStraight: '<path d="M5 19 19 5M10 5h9v9"/>',
  arrowCurved: '<path d="M4.5 19.5C6 11.5 11 6.75 19.5 5.25M14.25 3.75l5.25 1.5-2.25 4.75"/>',
  arrowDouble: '<path d="M6.5 17.5 17.5 6.5M11 6h7v7M13 18H6v-7"/>',
  textPlain: '<path d="M5.25 7.5V5.25h13.5V7.5M12 5.25v13.5M9.75 18.75h4.5"/>',
  textBadge: '<rect x="3.75" y="5.25" width="16.5" height="13.5" rx="3"/><path d="M8.25 9h7.5M12 9v6.75"/>',
  redactSolid: '<rect x="3.75" y="7" width="16.5" height="10" rx="2" fill="currentColor" stroke="none"/>',
  redactPixelate: '<path d="M4 4h5.4v5.4H4zM14.6 4H20v5.4h-5.4zM9.4 9.4h5.2v5.2H9.4zM4 14.6h5.4V20H4zM14.6 14.6H20V20h-5.4z" fill="currentColor" stroke="none"/>',
  redactBlur: '<path d="M12 3.75c3.5 4.25 5.25 7.25 5.25 9.75a5.25 5.25 0 0 1-10.5 0c0-2.5 1.75-5.5 5.25-9.75z"/>',
  shapeRect: '<rect x="3.75" y="5.75" width="16.5" height="12.5" rx="2"/>',
  shapeEllipse: '<ellipse cx="12" cy="12" rx="8.25" ry="6.25"/>',
  outline: '<rect x="4.5" y="4.5" width="15" height="15" rx="2.25"/>',
  fill: '<rect x="4.5" y="4.5" width="15" height="15" rx="2.25" fill="currentColor"/>',
  cornerRound: '<path d="M4.5 19.5V12a7.5 7.5 0 0 1 7.5-7.5h7.5"/>',
  cornerSquare: '<path d="M4.5 19.5v-15h15"/>',
  help:
    '<path d="M9.879 7.519c1.171-1.025 3.071-1.025 4.242 0 1.172 1.025 1.172 2.687 0 3.712-.203.179-.43.326-.67.442-.745.361-1.45.999-1.45 1.827v.75M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-9 5.25h.008v.008H12v-.008Z"/>',
} as const;

export type GlyphName = keyof typeof GLYPHS;
