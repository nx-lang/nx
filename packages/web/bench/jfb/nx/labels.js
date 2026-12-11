// js-framework-benchmark's row data, as its keyed apps build it (Apache-2.0, vendor/
// LICENSE-js-framework-benchmark): ids from 1 and a label of three random words.
const adjectives = [
  "pretty",
  "large",
  "big",
  "small",
  "tall",
  "short",
  "long",
  "handsome",
  "plain",
  "quaint",
  "clean",
  "elegant",
  "easy",
  "angry",
  "crazy",
  "helpful",
  "mushy",
  "odd",
  "unsightly",
  "adorable",
  "important",
  "inexpensive",
  "cheap",
  "expensive",
  "fancy"
];
const colors = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"];
const nouns = [
  "table",
  "chair",
  "house",
  "bbq",
  "desk",
  "car",
  "pony",
  "cookie",
  "sandwich",
  "burger",
  "pizza",
  "mouse",
  "keyboard"
];

const random = (max) => Math.round(Math.random() * 1000) % max;

let nextId = 1;

/** `count` new labels and the id of the first row they label; the ids run on from there. */
export function buildLabels(count) {
  const first = nextId;
  nextId += count;
  const labels = new Array(count);
  for (let i = 0; i < count; i++) {
    labels[i] =
      `${adjectives[random(adjectives.length)]} ${colors[random(colors.length)]} ${nouns[random(nouns.length)]}`;
  }
  return { first, labels };
}

/** The rows a first-build column renders, as host records. */
export function buildRows(count) {
  const { first, labels } = buildLabels(count);
  const rows = new Array(count);
  for (let i = 0; i < count; i++) {
    rows[i] = { $type: "RowData", id: first + i, label: labels[i] };
  }
  return rows;
}
