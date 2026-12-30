// The icons of the design: 24×24, drawn with a 1.8 stroke in currentColor. Circles and rectangles are
// written as paths; an entry {fill} is a filled shape without stroke.

const circle = (cx: number, cy: number, r: number) =>
  `M${cx - r} ${cy}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
const rect = (x: number, y: number, w: number, h: number, r: number) =>
  `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}` +
  `h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z`;

const book = ['M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5z', 'M4 19.5V21h16v-4'];

export type IconPath = string | { fill: string };

export const icons = {
  upload: ['M12 15V3M7 8l5-5 5 5', 'M20 15v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-4'],
  dollar: ['M12 2v20', 'M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 1 0 7H6'],
  lock: [rect(5, 11, 14, 10, 2), 'M8 11V8a4 4 0 0 1 8 0v3'],
  home: ['M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z'],
  radio: [
    'M4.9 19.1a10 10 0 0 1 0-14.2M19.1 4.9a10 10 0 0 1 0 14.2M7.8 16.2a6 6 0 0 1 0-8.4M16.2 7.8a6 6 0 0 1 0 8.4',
    circle(12, 12, 2)
  ],
  activity: ['M22 12h-4l-3 9L9 3l-3 9H2'],
  database: [
    'M3 5a9 3 0 1 0 18 0a9 3 0 1 0 -18 0',
    'M3 5v14a9 3 0 0 0 18 0V5',
    'M3 12a9 3 0 0 0 18 0'
  ],
  album: [circle(12, 12, 9), circle(12, 12, 2.5)],
  artist: [rect(9, 3, 6, 11, 3), 'M5 11a7 7 0 0 0 14 0M12 18v3'],
  track: ['M9 18V5l11-2v13', circle(6, 18, 3), circle(17, 16, 3)],
  bookmark: ['M6 3h12v18l-6-4-6 4z'],
  book,
  link: [
    'M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1',
    'M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1'
  ],
  audiobook: [...book, { fill: 'M10 8.5v4.5l3.5-2.25z' }],
  folder: ['M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z'],
  plus: ['M12 5v14M5 12h14'],
  search: [circle(11, 11, 7), 'm20 20-3.5-3.5'],
  sliders: [
    'M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0',
    circle(16, 6, 2),
    circle(10, 12, 2),
    circle(18, 18, 2)
  ],
  settings: [
    circle(12, 12, 3),
    'M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z'
  ],
  play: [{ fill: 'M7 4.5v15a1 1 0 0 0 1.5.86l12-7.5a1 1 0 0 0 0-1.72l-12-7.5A1 1 0 0 0 7 4.5z' }],
  pause: [{ fill: rect(6, 4.5, 4, 15, 1) }, { fill: rect(14, 4.5, 4, 15, 1) }],
  stop: [{ fill: rect(6, 6, 12, 12, 2) }],
  previous: [{ fill: 'M19 5v14L8 12z' }, 'M5 5v14'],
  next: [{ fill: 'M5 5v14l11-7z' }, 'M19 5v14'],
  shuffle: ['M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5'],
  repeat: ['m17 2 4 4-4 4', 'M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4', 'M21 13v2a3 3 0 0 1-3 3H3'],
  volume: ['M11 5 6 9H2v6h4l5 4z', 'M15.5 8.5a5 5 0 0 1 0 7'],
  'volume-off': ['M11 5 6 9H2v6h4l5 4z', 'm22 9-6 6M16 9l6 6'],
  lyrics: ['M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z'],
  'chevron-down': ['m6 9 6 6 6-6'],
  'chevron-up': ['m18 15-6-6-6 6'],
  close: ['M6 6l12 12M18 6 6 18'],
  more: [circle(5, 12, 1), circle(12, 12, 1), circle(19, 12, 1)],
  star: [{ fill: 'M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z' }],
  heart: [
    'M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21.2l8.8-8.8a5.5 5.5 0 0 0 0-7.8z'
  ],
  pin: ['M12 21s-7-6.2-7-11.5a7 7 0 0 1 14 0C19 14.8 12 21 12 21z', circle(12, 9.5, 2.5)],
  external: [
    'M14 4h6v6',
    'M20 4 11 13',
    'M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5'
  ],
  check: ['m5 12 5 5 9-10'],
  minus: ['M6 12h12'],
  globe: [circle(12, 12, 9), 'M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18'],
  grid: [rect(3, 3, 7, 7, 1), rect(14, 3, 7, 7, 1), rect(3, 14, 7, 7, 1), rect(14, 14, 7, 7, 1)],
  image: [rect(3, 3, 18, 18, 2), circle(9, 9, 2), 'm21 15-5-5L5 21'],
  list: ['M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01'],
  restore: ['M3 12a9 9 0 1 0 2.64-6.36L3 8', 'M3 3v5h5'],
  refresh: ['M21 12a9 9 0 1 1-2.64-6.36L21 8', 'M21 3v5h-5'],
  server: [rect(3, 4, 18, 7, 2), rect(3, 13, 18, 7, 2), 'M7 7.5h.01M7 16.5h.01'],
  sparkles: [
    'M9 3l1.8 5.2L16 10l-5.2 1.8L9 17l-1.8-5.2L2 10l5.2-1.8z',
    'M18 14l1.1 2.9L22 18l-2.9 1.1L18 22l-1.1-2.9L14 18l2.9-1.1z'
  ],
  user: [circle(12, 8, 4), 'M4 21a8 8 0 0 1 16 0'],
  alert: [circle(12, 12, 9), 'M12 7v6M12 16.5v.5'],
  // The shell: collapse and expand the sidebar, the drawer, back and forward, the user menu.
  'panel-close': [rect(3, 4, 18, 16, 2.5), 'M9 4v16', 'm16 10-2 2 2 2'],
  'panel-open': [rect(3, 4, 18, 16, 2.5), 'M9 4v16', 'm14 10 2 2-2 2'],
  menu: ['M4 6h16M4 12h16M4 18h16'],
  'chevron-left': ['m15 18-6-6 6-6'],
  'chevron-right': ['m9 18 6-6-6-6'],
  'chevrons-up-down': ['m7 9 5-5 5 5M7 15l5 5 5-5'],
  users: [
    circle(9, 8, 3.5),
    'M2.5 20a6.5 6.5 0 0 1 13 0',
    'M16 4.5a3.5 3.5 0 0 1 0 7M18.5 14.5a6.5 6.5 0 0 1 3 5.5'
  ],
  'sign-out': ['M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4M10 17l5-5-5-5M15 12H3'],
  // The profile: the devices of the sessions and the copy of a key.
  phone: [rect(7, 2.5, 10, 19, 2.5), 'M11 18.5h2'],
  desktop: [rect(3, 4, 18, 12, 2), 'M8 20h8M12 16v4'],
  // Where the log with the setup code is. The logos of the two platforms, in one color, only name them;
  // the license of the NixOS logo (CC BY 4.0) asks for the credit in README.md, "License".
  docker: [
    {
      fill: 'M20.5 5A2.5 2.5 0 0 0 18 7.5 2.5 2.5 0 0 0 15.5 5H12v2a3 3 0 0 0 3 3h1.5v1.5H15A4.5 4.5 0 0 1 10.5 7V5H4a4 4 0 0 0-4 4v6a4 4 0 0 0 4 4h11a4 4 0 0 0 4-4v-5h2a3 3 0 0 0 3-3V5Z'
    }
  ],
  nixos: [
    {
      fill: 'M7.352 1.592l-1.364.002L5.32 2.75l1.557 2.713-3.137-.008-1.32 2.34H14.11l-1.353-2.332-3.192-.006-2.214-3.865zm6.175 0l-2.687.025 5.846 10.127 1.341-2.34-1.59-2.765 2.24-3.85-.683-1.182h-1.336l-1.57 2.705-1.56-2.72zm6.887 4.195l-5.846 10.125 2.696-.008 1.601-2.76 4.453.016.682-1.183-.666-1.157-3.13-.008L21.778 8.1l-1.365-2.313zM9.432 8.086l-2.696.008-1.601 2.76-4.453-.016L0 12.02l.666 1.157 3.13.008-1.575 2.71 1.365 2.315L9.432 8.086zM7.33 12.25l-.006.01-.002-.004-1.342 2.34 1.59 2.765-2.24 3.85.684 1.182H7.35l.004-.006h.001l1.567-2.698 1.558 2.72 2.688-.026-.004-.006h.01L7.33 12.25zm2.55 3.93l1.354 2.332 3.192.006 2.215 3.865 1.363-.002.668-1.156-1.557-2.713 3.137.008 1.32-2.34H9.881Z'
    }
  ],
  copy: [rect(8, 8, 12, 12, 2), 'M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3'],
  // The sign-in pages: show and hide the password, the identity provider.
  eye: ['M2.5 12S6 5 12 5s9.5 7 9.5 7-3.5 7-9.5 7-9.5-7-9.5-7z', circle(12, 12, 3)],
  'eye-off': [
    'M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6 0 9.5 7 9.5 7a17 17 0 0 1-3 3.9M6.6 6.6A17 17 0 0 0 2.5 12S6 19 12 19a9.6 9.6 0 0 0 5.4-1.6',
    'M9.9 9.9a3 3 0 0 0 4.2 4.2'
  ],
  key: [circle(8, 15, 4), 'M11 12l9-9M17 6l3 3M14 9l2 2'],
  // The actions on albums, tracks and artists.
  'play-next': ['M4 6h10M4 12h10M4 18h6', { fill: 'M16 15v6l5-3z' }],
  'queue-add': ['M4 6h16M4 12h16M4 18h9M18 15v6M15 18h6'],
  download: ['M12 3v12M7 10l5 5 5-5M4 20h16'],
  disable: [circle(12, 12, 9), 'M5.6 5.6l12.8 12.8'],
  enable: [circle(12, 12, 9), { fill: 'M10 8.5v7l5.5-3.5z' }],
  columns: [rect(3, 4, 18, 16, 2.5), 'M9 4v16M15 4v16'],
  reset: ['M3 12a9 9 0 1 0 2.64-6.36L3 8', 'M3 3v5h5'],
  // The Folders page: a file that is not audio.
  file: ['M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z', 'M14 3v5h5'],
  // The playlists: the badge of a smart playlist, "Aggiungi a playlist", "Condividi".
  smart: [
    'M12 3v4M12 17v4M3 12h4M17 12h4M5.6 5.6l2.8 2.8M15.6 15.6l2.8 2.8M5.6 18.4l2.8-2.8M15.6 8.4l2.8-2.8'
  ],
  'playlist-add': ['M3 6h12M3 12h12M3 18h7', 'M17 14v7M13.5 17.5h7'],
  share: [circle(18, 5, 3), circle(6, 12, 3), circle(18, 19, 3), 'm8.6 13.5 6.8 4M15.4 6.5l-6.8 4'],
  edit: ['M4 20h4L19 9l-4-4L4 16z', 'M13.5 6.5l4 4'],
  trash: ['M4 7h16M10 11v6M14 11v6', 'M6 7l1 13h10l1-13M9 7V4h6v3'],
  'covers-small': [3, 9.5, 16].flatMap((y) =>
    [3, 9.5, 16].map((x) => ({ fill: rect(x, y, 5, 5, 1) }))
  ),
  'covers-medium': [3, 13].flatMap((y) => [3, 13].map((x) => ({ fill: rect(x, y, 8, 8, 1.5) }))),
  'covers-large': [{ fill: rect(3, 3, 18, 18, 2.5) }]
} satisfies Record<string, IconPath[]>;

export type IconName = keyof typeof icons;
