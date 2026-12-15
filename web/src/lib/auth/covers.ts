// The made-up covers of the sign-in and setup pages: a background and two shapes each.

// The colors and shapes of the design: [background, first shape, second shape].
const palette = [
  ['#1F3A5F', '#F2C14E', '#F78154'],
  ['#E9E3D5', '#D1495B', '#1E1E24'],
  ['#0F2E2A', '#7BD389', '#E8F7EE'],
  ['#2B193D', '#FF6F59', '#F5D547'],
  ['#F4A259', '#3D3B8E', '#F4F1DE'],
  ['#111111', '#E4E4E4', '#FF3C38'],
  ['#5B8E7D', '#F2E8CF', '#BC4B51'],
  ['#D6E4F0', '#1E56A0', '#163172'],
  ['#3A0CA3', '#F72585', '#4CC9F0'],
  ['#264653', '#E9C46A', '#E76F51'],
  ['#EDE7E3', '#16697A', '#FFA62B'],
  ['#1B1B1E', '#A3BCB6', '#F8F4E3'],
  ['#7A1E2C', '#F6BD60', '#F7EDE2'],
  ['#C9D6DF', '#52616B', '#1E2022'],
  ['#0B3954', '#BFD7EA', '#FF5A5F'],
  ['#F7D6BF', '#2E4057', '#66A182']
];
// left, top, width, height, border-radius, rotation of each of the two shapes of a cover.
export type Shape = [string, string, string, string, string, string];
const shapes: [Shape, Shape][] = [
  [
    ['18%', '14%', '64%', '64%', '50%', '0deg'],
    ['0%', '74%', '100%', '8%', '0', '0deg']
  ],
  [
    ['0%', '0%', '50%', '100%', '0', '0deg'],
    ['34%', '34%', '32%', '32%', '50%', '0deg']
  ],
  [
    ['20%', '32%', '60%', '68%', '999px 999px 0 0', '0deg'],
    ['64%', '12%', '14%', '14%', '50%', '0deg']
  ],
  [
    ['-15%', '34%', '130%', '18%', '0', '-18deg'],
    ['-15%', '58%', '130%', '7%', '0', '-18deg']
  ],
  [
    ['12%', '12%', '76%', '76%', '50%', '0deg'],
    ['31%', '31%', '38%', '38%', '50%', '0deg']
  ],
  [
    ['0%', '0%', '100%', '100%', '0 0 100% 0', '0deg'],
    ['62%', '62%', '24%', '24%', '50%', '0deg']
  ]
];
export const style = ([left, top, width, height, radius, rotate]: Shape, color: string) =>
  `left:${left};top:${top};width:${width};height:${height};border-radius:${radius};` +
  `transform:rotate(${rotate});background:${color}`;

/** The cover of colors `palette[colors]` and shapes `shapes[shape]`, as styles. */
export function madeUpCover(colors: number, shape: number) {
  const [bg, c1, c2] = palette[colors];
  const [s1, s2] = shapes[shape];
  // The rings of shape 4 cut the background out of the first circle.
  return { bg, first: style(s1, c1), second: style(s2, shape === 4 ? bg : c2) };
}
