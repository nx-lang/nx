var __defProp = Object.defineProperty;
var __export = (target, all) => {
  for (var name in all)
    __defProp(target, name, { get: all[name], enumerable: true });
};

// dist/src/limits.js
var limits_exports = {};
__export(limits_exports, {
  MAX_EXPRESSION_NESTING: () => MAX_EXPRESSION_NESTING,
  NX_DEFAULT_MAX_CALL_DEPTH: () => NX_DEFAULT_MAX_CALL_DEPTH,
  NX_DEFAULT_MAX_RANGE_LENGTH: () => NX_DEFAULT_MAX_RANGE_LENGTH,
  TEXT_UNITS: () => TEXT_UNITS
});
var NX_DEFAULT_MAX_CALL_DEPTH = 100;
var NX_DEFAULT_MAX_RANGE_LENGTH = 1e6;
var MAX_EXPRESSION_NESTING = 1e3;
var TEXT_UNITS = 64;

// dist/src/image.js
var image_exports = {};
__export(image_exports, {
  Cursor: () => Cursor,
  NX_IR_FLAGGED: () => NX_IR_FLAGGED,
  NX_IR_NONE: () => NX_IR_NONE,
  NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1: () => NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
  NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1: () => NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
  NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1: () => NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1: () => NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2: () => NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3: () => NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4: () => NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
  NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1: () => NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1: () => NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
  NX_IR_REQUIRED_FEATURE_KEYS_V1: () => NX_IR_REQUIRED_FEATURE_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1: () => NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
  NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1: () => NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
  NX_IR_REQUIRED_FEATURE_RANGES_V1: () => NX_IR_REQUIRED_FEATURE_RANGES_V1,
  NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1: () => NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1: () => NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
  NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1: () => NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1: () => NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1: () => NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
  NX_IR_RUNTIME_ABI: () => NX_IR_RUNTIME_ABI,
  NX_IR_SCHEMA_VERSION: () => NX_IR_SCHEMA_VERSION,
  NxIrImage: () => NxIrImage,
  NxIrRuntimeError: () => NxIrRuntimeError,
  admitsEmpty: () => admitsEmpty,
  admitsMany: () => admitsMany,
  binaryOperators: () => binaryOperators,
  componentFlags: () => componentFlags,
  constantKinds: () => constantKinds,
  constrainedInterval: () => constrainedInterval,
  declarationKinds: () => declarationKinds,
  diagnostic: () => diagnostic,
  fail: () => fail,
  failLimit: () => failLimit,
  float32Text: () => float32Text,
  float64Cells: () => float64Cells,
  float64View: () => float64View,
  intervalAdmits: () => intervalAdmits,
  intervalNumberText: () => intervalNumberText,
  intervalText: () => intervalText,
  intrinsicNames: () => intrinsicNames,
  isObjectType: () => isObjectType,
  layouts: () => layouts,
  littleEndian: () => littleEndian,
  nodeKinds: () => nodeKinds,
  occurrenceFlags: () => occurrenceFlags,
  prepareNxIrModule: () => prepareNxIrModule,
  tryPrepareNxIrModule: () => tryPrepareNxIrModule,
  typeKinds: () => typeKinds,
  unaryOperators: () => unaryOperators
});

// dist/src/color.js
var nxStandardColorNames = [
  "rgb",
  "rgba",
  "srgb",
  "linearRgb",
  "hsl",
  "hsv",
  "hwb",
  "displayP3",
  "oklab",
  "oklch",
  "parse",
  "tryParse",
  "validate",
  "inGamut",
  "toGamut",
  "toHex",
  "toCss",
  "toRgb",
  "toHsl",
  "toHsv",
  "toHwb",
  "toLinearRgb",
  "toOklab",
  "toOklch",
  "withAlpha",
  "fadeIn",
  "fadeOut",
  "lighten",
  "darken",
  "saturate",
  "desaturate",
  "rotateHue",
  "complement",
  "grayscale",
  "invert",
  "mix",
  "composite",
  "relativeLuminance",
  "contrastRatio",
  "bestTextColor"
];
var nxStandardColorArities = [
  3,
  4,
  4,
  4,
  4,
  4,
  4,
  4,
  4,
  4,
  1,
  1,
  1,
  2,
  2,
  1,
  1,
  1,
  1,
  1,
  1,
  1,
  1,
  1,
  2,
  2,
  2,
  2,
  2,
  2,
  2,
  2,
  1,
  1,
  2,
  4,
  2,
  1,
  2,
  3
];
var colorKeys = {
  srgb: ["r", "g", "b", "alpha"],
  displayP3: ["r", "g", "b", "alpha"],
  oklab: ["l", "a", "b", "alpha"],
  oklch: ["l", "c", "h", "alpha"]
};
var colorRank = { srgb: 0, displayP3: 1, oklab: 2, oklch: 2 };
var colorIsRgb = (space) => space === "srgb" || space === "displayP3";
var colorGamutTolerance = 2e-6;
var colorJnd = 0.02;
var colorMapEpsilon = 1e-4;
function colorError(field, code = "color-invalid-channel") {
  throw Object.assign(new Error(`Invalid color: ${field}`), { code });
}
function colorUnit(x, field = "channel") {
  if (!Number.isFinite(x) || x < 0 || x > 1)
    colorError(field);
  return x;
}
function colorFinite(x) {
  if (!Number.isFinite(x))
    colorError("non-finite channel");
  return x;
}
function colorRecord(name, keys, values) {
  return Object.assign({ $type: name }, Object.fromEntries(keys.map((key, i) => [key, values[i]])));
}
var colorNarrow = (x) => Math.fround(x) || 0;
function colorWrapHue(h) {
  h = (h % 360 + 360) % 360;
  return colorNarrow(h) >= 360 ? 0 : h;
}
function colorMakeIn(space, c) {
  const keys = colorKeys[space];
  c.forEach((x, i) => {
    if (space === "oklab" && (i === 1 || i === 2))
      colorFinite(x);
    else if (space === "oklch" && i === 1) {
      if (colorFinite(x) < 0)
        colorError(keys[i]);
    } else if (space === "oklch" && i === 2) {
      if (!(colorFinite(x) >= 0 && x < 360))
        colorError(keys[i]);
    } else
      colorUnit(x, keys[i]);
  });
  return colorRecord(`Color.${space}`, keys, c.map((x, i) => colorNarrow(space === "oklch" && i === 2 ? colorWrapHue(x) : x)));
}
function colorMake(c) {
  return colorMakeIn("srgb", c);
}
function colorFinish(space, c) {
  c = c.map((x) => colorFinite(x));
  if (space === "oklab")
    c[0] = Math.max(0, Math.min(1, c[0]));
  if (space === "oklch") {
    c[0] = Math.max(0, Math.min(1, c[0]));
    c[1] = Math.max(0, c[1]);
    c[2] = colorWrapHue(c[2]);
  }
  c[3] = Math.max(0, Math.min(1, c[3]));
  return colorMakeIn(space, c);
}
function colorRead(v) {
  if (v === null || typeof v !== "object")
    colorError("Color");
  const type = String(v.$type ?? "");
  const scope = type.lastIndexOf("::");
  const name = scope < 0 ? type : type.slice(scope + 2);
  const dot = name.lastIndexOf(".");
  const union = dot < 0 ? "" : name.slice(0, dot);
  const space = name.slice(dot + 1);
  if (!(union === "Color" || union.endsWith(".Color")) || !(space in colorKeys))
    colorError("Color");
  const keys = colorKeys[space];
  const c = keys.map((k) => {
    const x = v[k] === void 0 && k === "alpha" ? 1 : v[k];
    if (typeof x !== "number")
      colorError(k);
    colorFinite(x);
    if (Math.fround(x) !== x)
      colorError(k);
    return x;
  });
  colorMakeIn(space, c);
  if (Object.keys(v).some((k) => k !== "$type" && !keys.includes(k)))
    colorError("Color");
  return { space, c };
}
function colorClamp(x) {
  return Math.max(0, Math.min(1, colorFinite(x)));
}
function colorDecode(x) {
  const a = Math.abs(x), y = a <= 0.04045 ? a / 12.92 : ((a + 0.055) / 1.055) ** 2.4;
  return x < 0 ? -y : y;
}
function colorEncode(x) {
  const a = Math.abs(x), y = a <= 31308e-7 ? a * 12.92 : 1.055 * a ** (1 / 2.4) - 0.055;
  return x < 0 ? -y : y;
}
function colorHue(x) {
  colorFinite(x);
  return (x % 360 + 360) % 360;
}
function colorHsv(h, s, v) {
  h = colorHue(h) / 60;
  const f = h - Math.floor(h), p = v * (1 - s), q = v * (1 - s * f), t = v * (1 - s * (1 - f));
  return [
    [v, t, p],
    [q, v, p],
    [p, v, t],
    [p, q, v],
    [t, p, v],
    [v, p, q]
  ][Math.floor(h)];
}
function colorHsl(c) {
  const max = Math.max(...c.slice(0, 3)), min = Math.min(...c.slice(0, 3)), d = max - min, l = (max + min) / 2;
  let h = 0, s = 0;
  if (d !== 0) {
    s = d / (1 - Math.abs(2 * l - 1));
    h = 60 * (max === c[0] ? (c[1] - c[2]) / d % 6 : max === c[1] ? (c[2] - c[0]) / d + 2 : (c[0] - c[1]) / d + 4);
  }
  return [colorHue(h), s, l, c[3]];
}
function colorFromHsl(c) {
  const v = c[2] + c[1] * Math.min(c[2], 1 - c[2]), s = v === 0 ? 0 : 2 * (1 - c[2] / v);
  return [...colorHsv(c[0], s, v), c[3]];
}
var colorP3ToSrgb = [
  [1.2249401762805596, -0.22494017628055998, 0],
  [-0.04205695470968817, 1.0420569547096883, 0],
  [-0.019637554590334432, -0.07863604555063192, 1.0982736001409663]
];
var colorSrgbToP3 = [
  [0.8224619687143624, 0.17753803128563778, 0],
  [0.03319419885096163, 0.9668058011490381, 0],
  [0.01708263072112004, 0.07239744066396347, 0.9105199286149165]
];
function colorMul(m, v) {
  return m.map((row) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
}
function colorLinToLab(v) {
  const [r, g, b] = v, l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  ];
}
function colorLabToLin(v) {
  const [L, a, b] = v, l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s
  ];
}
function colorLabToLch(v) {
  return [v[0], Math.hypot(v[1], v[2]), colorWrapHue(Math.atan2(v[2], v[1]) * 180 / Math.PI)];
}
function colorLchToLab(v) {
  const h = v[2] * Math.PI / 180;
  return [v[0], v[1] * Math.cos(h), v[1] * Math.sin(h)];
}
function colorToLin(color) {
  const v = color.c.slice(0, 3);
  switch (color.space) {
    case "srgb":
      return v.map(colorDecode);
    case "displayP3":
      return colorMul(colorP3ToSrgb, v.map(colorDecode));
    case "oklab":
      return colorLabToLin(v);
    default:
      return colorLabToLin(colorLchToLab(v));
  }
}
function colorFromLin(space, v) {
  switch (space) {
    case "srgb":
      return v.map(colorEncode);
    case "displayP3":
      return colorMul(colorSrgbToP3, v).map(colorEncode);
    case "oklab":
      return colorLinToLab(v);
    default:
      return colorLabToLch(colorLinToLab(v));
  }
}
function colorConvert(color, space) {
  const v = color.c.slice(0, 3);
  let out;
  if (color.space === space)
    out = v;
  else if (color.space === "oklab" && space === "oklch")
    out = colorLabToLch(v);
  else if (color.space === "oklch" && space === "oklab")
    out = colorLchToLab(v);
  else if (colorIsRgb(color.space) && space === "oklch" && v[0] === v[1] && v[1] === v[2])
    out = [colorLinToLab(colorToLin(color))[0], 0, 0];
  else
    out = colorFromLin(space, colorToLin(color));
  return [...out, color.c[3]];
}
function colorRgbInGamut(v) {
  return v.every((x) => x >= -colorGamutTolerance && x <= 1 + colorGamutTolerance);
}
function colorInGamut(color, gamut) {
  return color.space === gamut || colorRgbInGamut(colorConvert(color, gamut).slice(0, 3));
}
function colorToGamut(color, gamut) {
  const alpha = color.c[3];
  if (color.space === gamut)
    return color.c.slice();
  const origin = colorConvert(color, "oklch").slice(0, 3);
  if (origin[0] >= 1)
    return [1, 1, 1, alpha];
  if (origin[0] <= 0)
    return [0, 0, 0, alpha];
  const direct = colorConvert(color, gamut).slice(0, 3);
  if (colorRgbInGamut(direct))
    return [...direct.map((x) => Math.max(0, Math.min(1, x))), alpha];
  const dest = (lch) => colorFromLin(gamut, colorLabToLin(colorLchToLab(lch)));
  const clip = (v) => v.map((x) => Math.max(0, Math.min(1, x)));
  const delta = (clipped2, lch) => {
    const a = colorLinToLab(colorToLin({ space: gamut, c: [...clipped2, alpha] })), b = colorLchToLab(lch);
    return Math.sqrt((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2);
  };
  const current = origin.slice();
  let clipped = clip(dest(current));
  if (delta(clipped, current) < colorJnd)
    return [...clipped, alpha];
  let min = 0, max = origin[1], minInGamut = true;
  while (max - min > colorMapEpsilon) {
    const chroma = (min + max) / 2;
    current[1] = chroma;
    const rgb = dest(current);
    if (minInGamut && colorRgbInGamut(rgb)) {
      min = chroma;
      continue;
    }
    clipped = clip(rgb);
    const e = delta(clipped, current);
    if (e < colorJnd) {
      if (colorJnd - e < colorMapEpsilon)
        break;
      minInGamut = false;
      min = chroma;
    } else
      max = chroma;
  }
  return [...clipped, alpha];
}
function colorFromLinIn(space, lin, alpha) {
  lin.forEach((x) => colorFinite(x));
  if (colorIsRgb(space)) {
    const direct = colorFromLin(space, lin);
    return colorMakeIn(space, colorRgbInGamut(direct) ? [...direct.map((x) => Math.max(0, Math.min(1, x))), alpha] : colorToGamut({ space: "oklab", c: [...colorLinToLab(lin), alpha] }, space));
  }
  return colorFinish(space, [...colorFromLin(space, lin), alpha]);
}
function colorFromLchIn(space, lch) {
  lch.forEach((x) => colorFinite(x));
  const color = {
    space: "oklch",
    c: [Math.max(0, Math.min(1, lch[0])), Math.max(0, lch[1]), colorWrapHue(lch[2]), lch[3]]
  };
  return colorIsRgb(space) ? colorMakeIn(space, colorToGamut(color, space)) : colorFinish(space, colorConvert(color, space));
}
function colorWider(a, b) {
  return colorRank[b] > colorRank[a] ? b : a;
}
function colorCss(color) {
  const [a, b, c, alpha] = color.c.map((x) => String(x === 0 ? 0 : x));
  switch (color.space) {
    case "srgb":
      return `rgb(${color.c.slice(0, 3).map((x) => String(x * 255 || 0)).join(" ")} / ${alpha})`;
    case "displayP3":
      return `color(display-p3 ${a} ${b} ${c} / ${alpha})`;
    default:
      return `${color.space}(${a} ${b} ${c} / ${alpha})`;
  }
}
function colorGamutArg(v) {
  if (v === "srgb" || v === "displayP3")
    return v;
  colorError("gamut");
}
function colorShown(color) {
  return colorToGamut(color, "srgb").map(colorNarrow);
}
function colorLuminance(c) {
  if (c[3] !== 1)
    colorError("alpha must be opaque");
  return 0.2126 * colorDecode(c[0]) + 0.7152 * colorDecode(c[1]) + 0.0722 * colorDecode(c[2]);
}
function colorContrast(a, b) {
  const x = colorLuminance(colorShown(a)), y = colorLuminance(colorShown(b));
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}
function colorWrite(color) {
  return colorMakeIn(color.space, color.c);
}
function colorParse(text) {
  if (typeof text !== "string")
    colorError("text");
  const source = text.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, "");
  try {
    return colorParseValue(source);
  } catch {
    throw Object.assign(new Error(`invalid standalone color: ${source}`), { code: "color-invalid-text" });
  }
}
function trimColorWhitespace(text) {
  return text.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, "");
}
function colorParseValue(text) {
  if (typeof text !== "string")
    colorError("text");
  const t = text.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, "").toLowerCase();
  if (t === "transparent")
    return colorMake([0, 0, 0, 0]);
  if (colorNamed[t])
    return colorMake(colorNamed[t].map((x) => x / 255).concat(1));
  if (/^#(?:[\da-f]{3}|[\da-f]{4}|[\da-f]{6}|[\da-f]{8})$/.test(t)) {
    let h = t.slice(1);
    if (h.length < 5)
      h = [...h].map((x) => x + x).join("");
    if (h.length === 6)
      h += "ff";
    return colorMake([0, 2, 4, 6].map((i) => parseInt(h.slice(i, i + 2), 16) / 255));
  }
  const m = /^(rgb|rgba|hsl|hsla|hwb|oklab|oklch|color)\(([\s\S]*)\)$/.exec(t);
  if (!m)
    colorError(text, "color-invalid-text");
  let name = m[1], body = m[2];
  if (body.includes(",") && !["rgb", "rgba", "hsl", "hsla"].includes(name))
    colorError(text, "color-invalid-text");
  if (body.includes(",") && body.includes("/"))
    colorError(text, "color-invalid-text");
  if (name === "color") {
    body = trimColorWhitespace(body);
    const p = /^(srgb|srgb-linear|display-p3)[\t\n\f\r ]+/.exec(body);
    if (!p)
      colorError(text, "color-invalid-text");
    name = p[1];
    body = body.slice(p[0].length);
  }
  const bad = () => colorError(text, "color-invalid-text");
  let tokens;
  if (body.includes(",")) {
    tokens = body.split(",").map((s) => trimColorWhitespace(s));
    if (tokens.length !== 3 && tokens.length !== 4)
      bad();
    if ((name === "rgb" || name === "rgba") && !(tokens.slice(0, 3).every((s) => s.endsWith("%")) || tokens.slice(0, 3).every((s) => !s.endsWith("%"))))
      bad();
  } else {
    const slash = body.split("/");
    if (slash.length > 2)
      bad();
    tokens = trimColorWhitespace(slash[0]).split(/[\t\n\f\r ]+/);
    if (tokens.length !== 3)
      bad();
    if (slash.length === 2)
      tokens.push(trimColorWhitespace(slash[1]));
  }
  const number = (s, scale = 1, hue = false) => {
    const match = /^([+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?)(%|deg|grad|rad|turn)?$/.exec(s);
    if (!match)
      return bad();
    if (match[2] && match[2] !== "%" && !hue)
      return bad();
    let x = Number(match[1]);
    if (match[2] === "%")
      x = x * scale / 100;
    else if (match[2] === "turn")
      x *= 360;
    else if (match[2] === "rad")
      x *= 180 / Math.PI;
    else if (match[2] === "grad")
      x *= 0.9;
    if (!Number.isFinite(x))
      return bad();
    return x;
  };
  if (["hsl", "hsla", "hwb"].includes(name) && (body.includes(",") && (!tokens[1].endsWith("%") || !tokens[2].endsWith("%")) || tokens[0].endsWith("%")))
    bad();
  if (name === "oklch" && tokens[2].endsWith("%"))
    bad();
  const a = tokens[3] === void 0 ? 1 : colorClamp(number(tokens[3]));
  let c, space = "srgb";
  if (name === "rgb" || name === "rgba")
    c = tokens.slice(0, 3).map((s) => colorClamp(number(s, 255) / 255)).concat(a);
  else if (name === "srgb" || name === "srgb-linear" || name === "display-p3") {
    if (name === "display-p3")
      space = "displayP3";
    c = tokens.slice(0, 3).map((s) => colorClamp(number(s))).map((x) => name === "srgb-linear" ? colorEncode(x) : x).concat(a);
  } else if (name === "hsl" || name === "hsla")
    c = colorFromHsl([
      number(tokens[0], 1, true),
      colorClamp(number(tokens[1], 100) / 100),
      colorClamp(number(tokens[2], 100) / 100),
      a
    ]);
  else if (name === "hwb") {
    let w = colorClamp(number(tokens[1], 100) / 100), b = colorClamp(number(tokens[2], 100) / 100);
    c = (w + b >= 1 ? [w / (w + b), w / (w + b), w / (w + b)] : colorHsv(number(tokens[0], 1, true), 1, 1).map((x) => x * (1 - w - b) + w)).concat(a);
  } else {
    const l = colorClamp(number(tokens[0])), x = number(tokens[1], 0.4);
    if (name === "oklch") {
      space = "oklch";
      c = [l, Math.max(0, x), number(tokens[2], 1, true), a];
    } else {
      space = "oklab";
      c = [l, x, number(tokens[2], 0.4), a];
    }
  }
  c.forEach(colorFinite);
  if (space === "srgb" || space === "displayP3")
    c = c.map(colorClamp);
  return colorFinish(space, c);
}
function nxStandardColor(op, args) {
  const name = nxStandardColorNames[op];
  if (args.length !== nxStandardColorArities[op])
    colorError("arity");
  if (name === "parse")
    return colorParse(args[0]);
  if (name === "tryParse") {
    try {
      return colorRecord("ParseResult.parsed", ["value"], [colorParse(args[0])]);
    } catch (e) {
      return colorRecord("ParseResult.invalid", ["message"], [e.message]);
    }
  }
  if (["rgb", "rgba", "srgb", "linearRgb", "hsl", "hsv", "hwb", "displayP3", "oklab", "oklch"].includes(name)) {
    let c = [args[0], args[1], args[2], args[3] ?? 1];
    c.forEach(colorFinite);
    colorUnit(c[3]);
    if (name === "rgb" || name === "rgba")
      c = c.slice(0, 3).map((x) => colorUnit(x / 255)).concat(c[3]);
    else if (name === "linearRgb")
      c = c.slice(0, 3).map((x) => colorEncode(colorUnit(x))).concat(c[3]);
    else if (name === "hsl") {
      colorUnit(c[1]);
      colorUnit(c[2]);
      c = colorFromHsl(c);
    } else if (name === "hsv") {
      colorUnit(c[1]);
      colorUnit(c[2]);
      c = colorHsv(c[0], c[1], c[2]).concat(c[3]);
    } else if (name === "hwb") {
      colorUnit(c[1]);
      colorUnit(c[2]);
      const sum = c[1] + c[2];
      c = (sum >= 1 ? [c[1] / sum, c[1] / sum, c[1] / sum] : colorHsv(c[0], 1, 1).map((x) => x * (1 - sum) + c[1])).concat(c[3]);
    } else if (name === "displayP3")
      return colorMakeIn("displayP3", c);
    else if (name === "oklab") {
      colorUnit(c[0]);
      return colorMakeIn("oklab", c);
    } else if (name === "oklch") {
      colorUnit(c[0]);
      if (c[1] < 0)
        colorError("c");
      c[2] = colorWrapHue(c[2]);
      return colorMakeIn("oklch", c);
    }
    return colorMake(c);
  }
  const color = colorRead(args[0]);
  if (name === "validate")
    return colorWrite(color);
  if (name === "inGamut")
    return colorInGamut(color, colorGamutArg(args[1]));
  if (name === "toGamut") {
    const gamut = colorGamutArg(args[1]);
    return colorMakeIn(gamut, colorToGamut(color, gamut));
  }
  if (name === "toHex")
    return "#" + colorShown(color).map((x) => Math.floor(x * 255 + 0.5).toString(16).padStart(2, "0")).join("");
  if (name === "toCss")
    return colorCss(color);
  if (name === "toOklab" || name === "toOklch") {
    const space = name === "toOklab" ? "oklab" : "oklch";
    return colorRecord(name.slice(2) + "Channels", colorKeys[space], colorConvert(color, space));
  }
  if (name.startsWith("to")) {
    const c = colorShown(color);
    let v, keys;
    switch (name) {
      case "toRgb":
        v = c.slice(0, 3).map((x) => x * 255).concat(c[3]);
        keys = ["r", "g", "b", "alpha"];
        break;
      case "toHsl":
        v = colorHsl(c);
        keys = ["h", "s", "l", "alpha"];
        break;
      case "toHsv": {
        v = colorHsl(c);
        const max = Math.max(...c.slice(0, 3)), min = Math.min(...c.slice(0, 3));
        v = [v[0], max === 0 ? 0 : (max - min) / max, max, c[3]];
        keys = ["h", "s", "v", "alpha"];
        break;
      }
      case "toHwb":
        v = [colorHsl(c)[0], Math.min(...c.slice(0, 3)), 1 - Math.max(...c.slice(0, 3)), c[3]];
        keys = ["h", "w", "b", "alpha"];
        break;
      default:
        v = c.slice(0, 3).map(colorDecode).concat(c[3]);
        keys = ["r", "g", "b", "alpha"];
    }
    return colorRecord(name.slice(2) + "Channels", keys, v);
  }
  if (["withAlpha", "fadeIn", "fadeOut"].includes(name)) {
    const a = colorUnit(args[1]), c = color.c.slice();
    if (name === "withAlpha")
      c[3] = a;
    else if (name === "fadeIn")
      c[3] = Math.min(1, c[3] + a);
    else
      c[3] = Math.max(0, c[3] - a);
    return colorMakeIn(color.space, c);
  }
  if (name === "invert") {
    const a = colorUnit(args[1]);
    const [space, c] = colorIsRgb(color.space) ? [color.space, color.c] : ["displayP3", colorToGamut(color, "displayP3")];
    return colorMakeIn(space, c.slice(0, 3).map((x) => Math.max(0, Math.min(1, x * (1 - a) + (1 - x) * a))).concat(c[3]));
  }
  if (["lighten", "darken", "saturate", "desaturate", "rotateHue", "complement", "grayscale"].includes(name)) {
    const v = colorConvert(color, "oklch");
    if (name === "complement")
      v[2] += 180;
    else if (name === "grayscale")
      v[1] = 0;
    else if (name === "rotateHue")
      v[2] += colorFinite(args[1]);
    else {
      const a = colorUnit(args[1]);
      if (name === "lighten")
        v[0] = Math.max(0, Math.min(1, v[0] + a));
      else if (name === "darken")
        v[0] = Math.max(0, Math.min(1, v[0] - a));
      else if (name === "saturate")
        v[1] *= 1 + a;
      else
        v[1] *= 1 - a;
    }
    return colorFromLchIn(color.space, v);
  }
  if (name === "relativeLuminance")
    return colorLuminance(colorShown(color));
  if (name === "contrastRatio")
    return colorContrast(color, colorRead(args[1]));
  if (name === "bestTextColor") {
    const a = colorRead(args[1]), b = colorRead(args[2]);
    return colorWrite(colorContrast(color, a) >= colorContrast(color, b) ? a : b);
  }
  if (name === "mix" || name === "composite") {
    const a = color, b = colorRead(args[1]), w = name === "mix" ? colorUnit(args[2]) : 0, space = name === "mix" ? args[3] : "linearSrgb";
    if (!["srgb", "linearSrgb", "oklab"].includes(space))
      colorError("space");
    if (name === "mix" && w === 0)
      return colorWrite(a);
    if (name === "mix" && w === 1)
      return colorWrite(b);
    const result = colorWider(a.space, b.space);
    const coords = (x) => space === "oklab" ? colorConvert(x, "oklab").slice(0, 3) : space === "srgb" ? colorToLin(x).map(colorEncode) : colorToLin(x);
    const pa = coords(a), pb = coords(b), wa = name === "mix" ? 1 - w : 1, wb = name === "mix" ? w : 1 - a.c[3], alpha = a.c[3] * wa + b.c[3] * wb;
    if (alpha <= 0)
      return colorMakeIn(result, [0, 0, 0, 0]);
    const out = pa.map((x, i) => (x * a.c[3] * wa + pb[i] * b.c[3] * wb) / alpha);
    if (space === "oklab" && !colorIsRgb(result))
      return colorFinish(result, result === "oklch" ? colorConvert({ space: "oklab", c: [...out, alpha] }, "oklch") : [...out, alpha]);
    const lin = space === "oklab" ? colorLabToLin(out) : space === "srgb" ? out.map(colorDecode) : out;
    return colorFromLinIn(result, lin, alpha);
  }
  colorError("operation");
}
var colorNamed = {
  aliceblue: [240, 248, 255],
  antiquewhite: [250, 235, 215],
  aqua: [0, 255, 255],
  aquamarine: [127, 255, 212],
  azure: [240, 255, 255],
  beige: [245, 245, 220],
  bisque: [255, 228, 196],
  black: [0, 0, 0],
  blanchedalmond: [255, 235, 205],
  blue: [0, 0, 255],
  blueviolet: [138, 43, 226],
  brown: [165, 42, 42],
  burlywood: [222, 184, 135],
  cadetblue: [95, 158, 160],
  chartreuse: [127, 255, 0],
  chocolate: [210, 105, 30],
  coral: [255, 127, 80],
  cornflowerblue: [100, 149, 237],
  cornsilk: [255, 248, 220],
  crimson: [220, 20, 60],
  cyan: [0, 255, 255],
  darkblue: [0, 0, 139],
  darkcyan: [0, 139, 139],
  darkgoldenrod: [184, 134, 11],
  darkgray: [169, 169, 169],
  darkgreen: [0, 100, 0],
  darkgrey: [169, 169, 169],
  darkkhaki: [189, 183, 107],
  darkmagenta: [139, 0, 139],
  darkolivegreen: [85, 107, 47],
  darkorange: [255, 140, 0],
  darkorchid: [153, 50, 204],
  darkred: [139, 0, 0],
  darksalmon: [233, 150, 122],
  darkseagreen: [143, 188, 143],
  darkslateblue: [72, 61, 139],
  darkslategray: [47, 79, 79],
  darkslategrey: [47, 79, 79],
  darkturquoise: [0, 206, 209],
  darkviolet: [148, 0, 211],
  deeppink: [255, 20, 147],
  deepskyblue: [0, 191, 255],
  dimgray: [105, 105, 105],
  dimgrey: [105, 105, 105],
  dodgerblue: [30, 144, 255],
  firebrick: [178, 34, 34],
  floralwhite: [255, 250, 240],
  forestgreen: [34, 139, 34],
  fuchsia: [255, 0, 255],
  gainsboro: [220, 220, 220],
  ghostwhite: [248, 248, 255],
  gold: [255, 215, 0],
  goldenrod: [218, 165, 32],
  gray: [128, 128, 128],
  green: [0, 128, 0],
  greenyellow: [173, 255, 47],
  grey: [128, 128, 128],
  honeydew: [240, 255, 240],
  hotpink: [255, 105, 180],
  indianred: [205, 92, 92],
  indigo: [75, 0, 130],
  ivory: [255, 255, 240],
  khaki: [240, 230, 140],
  lavender: [230, 230, 250],
  lavenderblush: [255, 240, 245],
  lawngreen: [124, 252, 0],
  lemonchiffon: [255, 250, 205],
  lightblue: [173, 216, 230],
  lightcoral: [240, 128, 128],
  lightcyan: [224, 255, 255],
  lightgoldenrodyellow: [250, 250, 210],
  lightgray: [211, 211, 211],
  lightgreen: [144, 238, 144],
  lightgrey: [211, 211, 211],
  lightpink: [255, 182, 193],
  lightsalmon: [255, 160, 122],
  lightseagreen: [32, 178, 170],
  lightskyblue: [135, 206, 250],
  lightslategray: [119, 136, 153],
  lightslategrey: [119, 136, 153],
  lightsteelblue: [176, 196, 222],
  lightyellow: [255, 255, 224],
  lime: [0, 255, 0],
  limegreen: [50, 205, 50],
  linen: [250, 240, 230],
  magenta: [255, 0, 255],
  maroon: [128, 0, 0],
  mediumaquamarine: [102, 205, 170],
  mediumblue: [0, 0, 205],
  mediumorchid: [186, 85, 211],
  mediumpurple: [147, 112, 219],
  mediumseagreen: [60, 179, 113],
  mediumslateblue: [123, 104, 238],
  mediumspringgreen: [0, 250, 154],
  mediumturquoise: [72, 209, 204],
  mediumvioletred: [199, 21, 133],
  midnightblue: [25, 25, 112],
  mintcream: [245, 255, 250],
  mistyrose: [255, 228, 225],
  moccasin: [255, 228, 181],
  navajowhite: [255, 222, 173],
  navy: [0, 0, 128],
  oldlace: [253, 245, 230],
  olive: [128, 128, 0],
  olivedrab: [107, 142, 35],
  orange: [255, 165, 0],
  orangered: [255, 69, 0],
  orchid: [218, 112, 214],
  palegoldenrod: [238, 232, 170],
  palegreen: [152, 251, 152],
  paleturquoise: [175, 238, 238],
  palevioletred: [219, 112, 147],
  papayawhip: [255, 239, 213],
  peachpuff: [255, 218, 185],
  peru: [205, 133, 63],
  pink: [255, 192, 203],
  plum: [221, 160, 221],
  powderblue: [176, 224, 230],
  purple: [128, 0, 128],
  rebeccapurple: [102, 51, 153],
  red: [255, 0, 0],
  rosybrown: [188, 143, 143],
  royalblue: [65, 105, 225],
  saddlebrown: [139, 69, 19],
  salmon: [250, 128, 114],
  sandybrown: [244, 164, 96],
  seagreen: [46, 139, 87],
  seashell: [255, 245, 238],
  sienna: [160, 82, 45],
  silver: [192, 192, 192],
  skyblue: [135, 206, 235],
  slateblue: [106, 90, 205],
  slategray: [112, 128, 144],
  slategrey: [112, 128, 144],
  snow: [255, 250, 250],
  springgreen: [0, 255, 127],
  steelblue: [70, 130, 180],
  tan: [210, 180, 140],
  teal: [0, 128, 128],
  thistle: [216, 191, 216],
  tomato: [255, 99, 71],
  turquoise: [64, 224, 208],
  violet: [238, 130, 238],
  wheat: [245, 222, 179],
  white: [255, 255, 255],
  whitesmoke: [245, 245, 245],
  yellow: [255, 255, 0],
  yellowgreen: [154, 205, 50]
};

// dist/src/math.js
var nxStandardMathNames = [
  "sin",
  "cos",
  "tan",
  "asin",
  "acos",
  "atan",
  "atan2",
  "sqrt",
  "hypot",
  "abs",
  "sign",
  "min",
  "max",
  "clamp",
  "floor",
  "ceil",
  "round",
  "roundTiesToEven",
  "trunc",
  "degreesToRadians",
  "radiansToDegrees",
  "lerp"
];
var nxStandardMathArities = [1, 1, 1, 1, 1, 1, 2, 1, 2, 1, 1, 2, 2, 3, 1, 1, 1, 1, 1, 1, 1, 3];
function nxStandardMath(op, args) {
  const name = nxStandardMathNames[op];
  const fail2 = (code, detail) => {
    throw Object.assign(new Error(`${name ?? op}: ${detail}`), { code });
  };
  if (name === void 0 || args.length !== nxStandardMathArities[op]) {
    return fail2("nx-math-domain", "unknown operation or wrong argument count");
  }
  if (args.some((x2) => !Number.isFinite(x2))) {
    return fail2("nx-math-non-finite-input", "arguments must be finite");
  }
  const x = args[0];
  const y = args[1];
  const t = args[2];
  if (name === "sqrt" && x < 0 || (name === "asin" || name === "acos") && Math.abs(x) > 1 || name === "clamp" && y > t) {
    return fail2("nx-math-domain", "invalid domain or bounds");
  }
  let result;
  switch (name) {
    case "sin":
      result = Math.sin(x);
      break;
    case "cos":
      result = Math.cos(x);
      break;
    case "tan":
      result = Math.tan(x);
      break;
    case "asin":
      result = Math.asin(x);
      break;
    case "acos":
      result = Math.acos(x);
      break;
    case "atan":
      result = Math.atan(x);
      break;
    case "atan2":
      result = Math.atan2(x, y);
      break;
    case "sqrt":
      result = Math.sqrt(x);
      break;
    case "hypot":
      result = Math.hypot(x, y);
      break;
    case "abs":
      result = Math.abs(x);
      break;
    case "sign":
      result = Math.sign(x);
      break;
    case "min":
      result = Math.min(x, y);
      break;
    case "max":
      result = Math.max(x, y);
      break;
    case "clamp":
      result = Math.min(Math.max(x, y), t);
      break;
    case "floor":
      result = Math.floor(x);
      break;
    case "ceil":
      result = Math.ceil(x);
      break;
    case "round":
      result = Math.round(x);
      break;
    case "roundTiesToEven": {
      const floor = Math.floor(x);
      const distance = x - floor;
      result = distance < 0.5 ? floor : distance > 0.5 ? floor + 1 : floor % 2 === 0 ? floor : floor + 1;
      if (result === 0 && (x < 0 || Object.is(x, -0)))
        result = -0;
      break;
    }
    case "trunc":
      result = Math.trunc(x);
      break;
    case "degreesToRadians":
      result = x * (Math.PI / 180);
      break;
    case "radiansToDegrees":
      result = x * (180 / Math.PI);
      break;
    case "lerp":
      result = t === 0 ? x : t === 1 ? y : x === y ? x : x <= 0 && y >= 0 || x >= 0 && y <= 0 ? (1 - t) * x + t * y : x + t * (y - x);
      if (!Number.isFinite(result))
        result = (1 - t) * x + t * y;
      if (!Number.isFinite(result))
        result = (x * 0.5 + t * (y * 0.5 - x * 0.5)) * 2;
      break;
  }
  if (!Number.isFinite(result))
    return fail2("nx-math-overflow", "result is not finite");
  return result;
}

// dist/src/construct.js
var NONE = 4294967295;
var HANDLER_FIELD = 1073741824;
var RESERVED_FIELD_BIT = 2147483648;
var FIELD_CONTENT = 1;
var decoder = new TextDecoder();
var known = Object.fromEntries(["$bindings", "$spread", "content", "boolean", "string", "object", "int", "int32", "int64", "float32", "float64"].map((name) => [name.replace("$", ""), new TextEncoder().encode(name)]));
var Names = class {
  #byHash = /* @__PURE__ */ new Map();
  #bytes = [];
  /** For each name, the name without a leading `on`: its number, `-1` without the prefix, `-2` unknown. */
  #withoutOn = [];
  /** The tag of a `$spread` binding bag, which is an element node and no construction. */
  bindings = this.#known(known.bindings);
  /** The property name of a spread. */
  spread = this.#known(known.spread);
  /** The name of an element's content. */
  content = this.#known(known.content);
  boolean = this.#known(known.boolean);
  string = this.#known(known.string);
  object = this.#known(known.object);
  int = this.#known(known.int);
  int32 = this.#known(known.int32);
  int64 = this.#known(known.int64);
  float32 = this.#known(known.float32);
  float64 = this.#known(known.float64);
  #known(bytes) {
    return this.intern(bytes, 0, bytes.length);
  }
  /**
   * The number of the name the bytes of `bytes` from `start` to `end` spell. A view of the bytes
   * is kept, so they must not change.
   */
  intern(bytes, start, end) {
    let hash = 2166136261;
    for (let at = start; at < end; at += 1) {
      hash = Math.imul(hash ^ bytes[at], 16777619);
    }
    const found = this.#byHash.get(hash);
    if (found === void 0) {
      const id2 = this.#add(bytes, start, end);
      this.#byHash.set(hash, id2);
      return id2;
    }
    if (typeof found === "number") {
      if (sameBytes(this.#bytes[found], bytes, start, end)) {
        return found;
      }
      const id2 = this.#add(bytes, start, end);
      this.#byHash.set(hash, [found, id2]);
      return id2;
    }
    for (const candidate of found) {
      if (sameBytes(this.#bytes[candidate], bytes, start, end)) {
        return candidate;
      }
    }
    const id = this.#add(bytes, start, end);
    found.push(id);
    return id;
  }
  #add(bytes, start, end) {
    this.#bytes.push(bytes.subarray(start, end));
    this.#withoutOn.push(-2);
    return this.#bytes.length - 1;
  }
  /** The name `name` without its leading `on`, or `-1` when it does not begin with `on`. */
  withoutOn(name) {
    let stripped = this.#withoutOn[name];
    if (stripped === -2) {
      const bytes = this.#bytes[name];
      stripped = bytes.length >= 2 && bytes[0] === 111 && bytes[1] === 110 ? this.intern(bytes, 2, bytes.length) : -1;
      this.#withoutOn[name] = stripped;
    }
    return stripped;
  }
  /** The name as text, for a message. Bytes that are not UTF-8 read as U+FFFD. */
  text(name) {
    return decoder.decode(this.#bytes[name]);
  }
};
function sameBytes(name, bytes, start, end) {
  if (name.length !== end - start) {
    return false;
  }
  for (let at = 0; at < name.length; at += 1) {
    if (name[at] !== bytes[start + at]) {
      return false;
    }
  }
  return true;
}
var ItemKind;
(function(ItemKind2) {
  ItemKind2[ItemKind2["Primitive"] = 0] = "Primitive";
  ItemKind2[ItemKind2["Nominal"] = 1] = "Nominal";
  ItemKind2[ItemKind2["Other"] = 2] = "Other";
})(ItemKind || (ItemKind = {}));
var FieldDefault;
(function(FieldDefault2) {
  FieldDefault2[FieldDefault2["None"] = 0] = "None";
  FieldDefault2[FieldDefault2["Local"] = 1] = "Local";
  FieldDefault2[FieldDefault2["Linked"] = 2] = "Linked";
})(FieldDefault || (FieldDefault = {}));
var Constructed = class {
  names;
  fields;
  emits;
  update;
  constant;
  linked;
  #byName = /* @__PURE__ */ new Map();
  #emitByName = /* @__PURE__ */ new Map();
  /** The content field, or `-1`. */
  contentField;
  /** Whether the content field admits many items. */
  contentMany;
  /** The fields with a declared default, in field order. */
  defaulted;
  /** The construction as a target. */
  target = { kind: "declared", declared: this };
  constructor(names, fields, emits, update, constant, linked) {
    this.names = names;
    this.fields = fields;
    this.emits = emits;
    this.update = update;
    this.constant = constant;
    this.linked = linked;
    const defaulted = [];
    let contentField = -1;
    let contentMany = false;
    for (let index = 0; index < fields.length; index += 1) {
      const field = fields[index];
      if (!this.#byName.has(field.name)) {
        this.#byName.set(field.name, index);
      }
      if (field.default !== FieldDefault.None) {
        defaulted.push(index);
      }
      if (contentField === -1 && field.content) {
        contentField = index;
        contentMany = field.many;
      }
    }
    for (let index = 0; index < (emits?.length ?? 0); index += 1) {
      const emit = emits[index];
      if (!this.#emitByName.has(emit)) {
        this.#emitByName.set(emit, index);
      }
    }
    this.contentField = contentField;
    this.contentMany = contentMany;
    this.defaulted = defaulted;
  }
  /**
   * The field reference a property name addresses: a handler reference, bit 30 over the emit's
   * index, when a component's property is `on` followed by one of its emits, and the field's index
   * otherwise.
   */
  reference(name) {
    if (this.#emitByName.size > 0) {
      const stripped = this.names.withoutOn(name);
      const emit = stripped === -1 ? void 0 : this.#emitByName.get(stripped);
      if (emit !== void 0) {
        return (HANDLER_FIELD | emit) >>> 0;
      }
    }
    return this.#byName.get(name);
  }
  /** Whether a field reference is inside the declaration's lists. */
  holds(reference) {
    const index = (reference & ~HANDLER_FIELD) >>> 0;
    if (this.emits !== void 0 && (reference & HANDLER_FIELD) !== 0) {
      return index < this.emits.length;
    }
    return index < this.fields.length;
  }
  /** The field a plain reference names. */
  field(reference) {
    if ((reference & HANDLER_FIELD) !== 0) {
      return void 0;
    }
    return this.fields[reference];
  }
};
var UNSEEN = { kind: "unseen" };
var NodeClass;
(function(NodeClass2) {
  NodeClass2[NodeClass2["NotConstruction"] = 0] = "NotConstruction";
  NodeClass2[NodeClass2["Construction"] = 1] = "Construction";
  NodeClass2[NodeClass2["Unseen"] = 2] = "Unseen";
})(NodeClass || (NodeClass = {}));
var Unresolved;
(function(Unresolved2) {
  Unresolved2[Unresolved2["NotConstruction"] = 0] = "NotConstruction";
  Unresolved2[Unresolved2["Undeclared"] = 1] = "Undeclared";
  Unresolved2[Unresolved2["WrongKind"] = 2] = "WrongKind";
})(Unresolved || (Unresolved = {}));
var Resolver = class {
  source;
  /** By slot, then by name; `null` for a declaration the source does not have. */
  #described = [];
  constructor(source) {
    this.source = source;
  }
  #describe(slot, name) {
    let bySlot = this.#described[slot];
    if (bySlot === void 0) {
      bySlot = /* @__PURE__ */ new Map();
      this.#described[slot] = bySlot;
    }
    const known2 = bySlot.get(name);
    if (known2 !== void 0) {
      return known2 ?? void 0;
    }
    const linked = slot !== 0;
    const names = this.source.names;
    const facts = this.source.declaration(slot, name);
    let found;
    if (facts === void 0) {
      found = void 0;
    } else if (facts.kind === "record") {
      found = { kind: "record", found: new Constructed(names, facts.fields, void 0, facts.update, false, linked) };
    } else if (facts.kind === "component") {
      found = { kind: "component", found: new Constructed(names, facts.props, facts.emits, false, false, linked) };
    } else if (facts.kind === "union") {
      const cases = /* @__PURE__ */ new Map();
      for (const unionCase of facts.cases) {
        if (!cases.has(unionCase.name)) {
          cases.set(unionCase.name, new Constructed(names, unionCase.fields, void 0, false, unionCase.constant, linked));
        }
      }
      found = { kind: "union", cases };
    } else {
      found = { kind: "other" };
    }
    bySlot.set(name, found ?? null);
    return found;
  }
  /**
   * Whether `node` is a construction: a `record` or `component` node, an `element` node that is no
   * binding bag, or a `unionCase` node of a case that is not constant.
   */
  classify(node) {
    const head = this.source.nodeHead(node);
    if (head === void 0) {
      return NodeClass.NotConstruction;
    }
    switch (head.kind) {
      case nodeKinds.record:
      case nodeKinds.component:
        return NodeClass.Construction;
      case nodeKinds.element:
        return head.name === this.source.names.bindings ? NodeClass.NotConstruction : NodeClass.Construction;
      case nodeKinds.unionCase:
        if (!this.source.sees(head.slot)) {
          return NodeClass.Unseen;
        }
        return this.#case(head)?.constant === true ? NodeClass.NotConstruction : NodeClass.Construction;
      default:
        return NodeClass.NotConstruction;
    }
  }
  #case(head) {
    const described = this.#describe(head.slot, head.name);
    return described?.kind === "union" ? described.cases.get(head.case) : void 0;
  }
  /** Whether a `unionCase` node names a constant case of a union the source sees. */
  isConstantCase(node) {
    const head = this.source.nodeHead(node);
    return head !== void 0 && head.kind === nodeKinds.unionCase && this.#case(head)?.constant === true;
  }
  /** What construction node `node` builds, or why it does not resolve. */
  target(node) {
    const head = this.source.nodeHead(node);
    if (head === void 0) {
      return Unresolved.NotConstruction;
    }
    const { kind, slot, name, case: caseName } = head;
    if (kind === nodeKinds.element) {
      return { kind: "element", tag: name };
    }
    if (!this.source.sees(slot)) {
      return UNSEEN;
    }
    const described = this.#describe(slot, name);
    if (described === void 0) {
      return Unresolved.Undeclared;
    }
    if (kind === nodeKinds.record && described.kind === "record" || kind === nodeKinds.component && described.kind === "component") {
      return described.found.target;
    }
    if (kind === nodeKinds.unionCase && described.kind === "union") {
      return described.cases.get(caseName)?.target ?? Unresolved.WrongKind;
    }
    return Unresolved.WrongKind;
  }
};
function literalIsValue(names, literal, field) {
  if (field.many) {
    return false;
  }
  const primitive = field.item === ItemKind.Primitive ? field.primitive : -1;
  const isObject2 = primitive === names.object;
  switch (literal.kind) {
    // `{}` at an optional field is omitted by normalization.
    case "emptyArray":
      return !field.empty && isObject2;
    case "bool":
      return primitive === names.boolean || isObject2;
    case "string":
      return primitive === names.string || isObject2;
    case "int":
      return primitive === names.int || primitive === names.int64 || primitive === names.float64 || isObject2 || primitive === names.int32 && literal.value >= -2147483648n && literal.value <= 2147483647n || primitive === names.float32 && isFloat32Value(literal.wide);
    case "bigint":
      return false;
    case "float":
      return primitive === names.float64 || isObject2 || primitive === names.float32 && isFloat32Value(literal.value);
    case "case":
      return field.item === ItemKind.Nominal && field.union || primitive === names.string || isObject2;
  }
}
function isFloat32Value(wide) {
  const integral = Number.isFinite(wide) && Math.trunc(wide) === wide;
  return !integral || Math.fround(wide) === wide;
}
function cell(cells, at) {
  return cells[at] ?? NONE;
}
var ImageModule = class {
  image;
  names;
  #declarations;
  /** The number of each string a check has named, `0` for one it has not, else the name plus one. */
  #named;
  /** The string blob, and the offset of each string in it. */
  #blob;
  #offsets;
  constructor(image, names) {
    this.image = image;
    this.names = names;
    this.#named = new Uint32Array(image.stringCount);
    const strings = image.stringTable;
    this.#blob = strings.bytes;
    this.#offsets = strings.offsets;
  }
  /** The name string `index` spells. A string outside the table is the empty name. */
  name(index) {
    const found = this.#named[index];
    if (found === void 0) {
      return this.names.intern(this.#blob, 0, 0);
    }
    if (found !== 0) {
      return found - 1;
    }
    const name = this.names.intern(this.#blob, this.#offsets[index], this.#offsets[index + 1]);
    this.#named[index] = name + 1;
    return name;
  }
  /** The index of the declaration named `name`, the first of that name. */
  declarationIndex(name) {
    if (this.#declarations === void 0) {
      const count = this.image.entryCount("declarations");
      const declarations = /* @__PURE__ */ new Map();
      for (let index = 0; index < count; index += 1) {
        const declared = this.name(cell(this.image.entry("declarations", index), 1));
        if (!declarations.has(declared)) {
          declarations.set(declared, index);
        }
      }
      this.#declarations = declarations;
    }
    return this.#declarations.get(name);
  }
};
function fieldCells(cells, at) {
  const count = cells[at];
  if (count === void 0) {
    return void 0;
  }
  const end = at + 1 + count * 4;
  if (end > cells.length) {
    return void 0;
  }
  return { fields: cells.subarray(at + 1, end), end };
}
var ImageSource = class {
  module;
  linked;
  names;
  #pool;
  #offsets;
  #nodes;
  #head = { kind: 0, slot: 0, name: 0, case: -1 };
  /** A source that sees the image alone, or with `linked` the modules it finds for the image's slots. */
  constructor(module, linked) {
    this.module = module;
    this.linked = linked;
    this.names = module.names;
    const nodes = module.image.cells("nodes");
    this.#pool = nodes.pool;
    this.#offsets = nodes.offsets;
    this.#nodes = nodes.count;
  }
  /** The module in `slot` of `module`'s own table, which is where a type of one of its declarations names a nominal. */
  moduleFrom(module, slot) {
    return this.#moduleFrom(module, slot);
  }
  #moduleFrom(module, slot) {
    if (slot === 0) {
      return module;
    }
    return this.linked?.(module, slot);
  }
  /** Whether the nominal `name` in `slot` of `module`'s table is a union the source sees. */
  #isUnion(module, slot, name) {
    const declaring = this.#moduleFrom(module, slot);
    if (declaring === void 0) {
      return false;
    }
    const index = declaring.declarationIndex(name);
    return index !== void 0 && declaring.image.entry("declarations", index)[0] === declarationKinds.union;
  }
  #fields(module, fields, local) {
    const { count: types, offsets, pool } = module.image.cells("types");
    const facts = [];
    for (let at = 0; at + 4 <= fields.length; at += 4) {
      let type = fields[at + 1];
      let many = false;
      let empty = false;
      let entry = type < types ? offsets[type] : -1;
      if (entry !== -1 && pool[entry] === typeKinds.seq) {
        const occurrence = entry + 2 < offsets[type + 1] ? pool[entry + 2] : 0;
        many = (occurrence & occurrenceFlags.many) !== 0;
        empty = (occurrence & occurrenceFlags.empty) !== 0;
        type = entry + 1 < offsets[type + 1] ? pool[entry + 1] : NONE;
        entry = type < types ? offsets[type] : -1;
      }
      let item = ItemKind.Other;
      let primitive = -1;
      let union = false;
      for (let step = 0; step < 2 && entry !== -1; step += 1) {
        const end = offsets[type + 1];
        const kind = entry < end ? pool[entry] : -1;
        const first = entry + 1 < end ? pool[entry + 1] : NONE;
        if (kind === typeKinds.constrained) {
          type = first;
          entry = type < types ? offsets[type] : -1;
          continue;
        }
        if (kind === typeKinds.primitive) {
          item = ItemKind.Primitive;
          primitive = module.name(first);
        } else if (kind === typeKinds.nominal) {
          item = ItemKind.Nominal;
          union = this.#isUnion(module, first, module.name(entry + 2 < end ? pool[entry + 2] : NONE));
        }
        break;
      }
      const node = fields[at + 2];
      facts.push({
        name: module.name(fields[at]),
        many,
        empty,
        item,
        primitive,
        union,
        default: node === NONE ? FieldDefault.None : local ? FieldDefault.Local : FieldDefault.Linked,
        defaultNode: node,
        content: (fields[at + 3] & FIELD_CONTENT) !== 0
      });
    }
    return facts;
  }
  nodeHead(node) {
    if (node >= this.#nodes) {
      return void 0;
    }
    const pool = this.#pool;
    const at = this.#offsets[node];
    const length = this.#offsets[node + 1] - at;
    const kind = length === 0 ? -1 : pool[at];
    const head = this.#head;
    switch (kind) {
      case nodeKinds.record:
      case nodeKinds.component:
      case nodeKinds.element:
        if (length < 3) {
          return void 0;
        }
        head.case = -1;
        break;
      case nodeKinds.unionCase:
        if (length < 4) {
          return void 0;
        }
        head.case = this.module.name(pool[at + 3]);
        break;
      default:
        return void 0;
    }
    head.kind = kind;
    head.slot = pool[at + 1];
    head.name = this.module.name(pool[at + 2]);
    return head;
  }
  sees(slot) {
    return this.#moduleFrom(this.module, slot) !== void 0;
  }
  declaration(slot, name) {
    const module = this.#moduleFrom(this.module, slot);
    if (module === void 0) {
      return void 0;
    }
    const local = slot === 0;
    const index = module.declarationIndex(name);
    if (index === void 0) {
      return void 0;
    }
    const cells = module.image.entry("declarations", index);
    switch (cells[0]) {
      case void 0:
        return void 0;
      case declarationKinds.record: {
        const list = fieldCells(cells, 2);
        if (list === void 0) {
          return void 0;
        }
        const references = cells[list.end];
        if (references === void 0) {
          return void 0;
        }
        const update = cells[list.end + 2 + references * 2];
        if (update === void 0) {
          return void 0;
        }
        return { kind: "record", fields: this.#fields(module, list.fields, local), update: update !== NONE };
      }
      case declarationKinds.component: {
        const props = fieldCells(cells, 2);
        const state = props === void 0 ? void 0 : fieldCells(cells, props.end);
        if (props === void 0 || state === void 0) {
          return void 0;
        }
        const at = state.end + 2;
        const count = cells[at];
        if (count === void 0 || at + 1 + count * 3 > cells.length) {
          return void 0;
        }
        const emits = [];
        for (let emit = 0; emit < count; emit += 1) {
          emits.push(module.name(cells[at + 1 + emit * 3]));
        }
        return { kind: "component", props: this.#fields(module, props.fields, local), emits };
      }
      case declarationKinds.union: {
        const count = Math.min(cells[2] ?? 0, cells.length);
        const cases = [];
        let at = 3;
        for (let index2 = 0; index2 < count; index2 += 1) {
          const caseName = cells[at];
          const list = caseName === void 0 ? void 0 : fieldCells(cells, at + 1);
          if (caseName === void 0 || list === void 0) {
            break;
          }
          cases.push({
            name: module.name(caseName),
            constant: (cells[list.end] ?? 0) !== 0,
            fields: this.#fields(module, list.fields, local)
          });
          at = list.end + 1;
        }
        return { kind: "union", cases };
      }
      default:
        return { kind: "other" };
    }
  }
};

// dist/src/environment.js
var environment_exports = {};
__export(environment_exports, {
  NxEnvironment: () => NxEnvironment,
  addInput: () => addInput,
  addUse: () => addUse,
  beginEnvironment: () => beginEnvironment,
  bundleEntriesOf: () => bundleEntriesOf,
  capturedOverrides: () => capturedOverrides,
  derivedOf: () => derivedOf,
  derivedResult: () => derivedResult,
  enterKept: () => enterKept,
  environment: () => environment,
  environmentByHostName: () => environmentByHostName,
  environmentField: () => environmentField,
  environmentIndex: () => environmentIndex,
  environmentValueOf: () => environmentValueOf,
  evalEnvironmentBundle: () => evalEnvironmentBundle,
  evalEnvironmentProvide: () => evalEnvironmentProvide,
  evalEnvironmentRead: () => evalEnvironmentRead,
  inEnvironment: () => inEnvironment,
  newEnvironmentState: () => newEnvironmentState,
  newTrack: () => newTrack,
  nodeChildren: () => nodeChildren,
  overrideEntry: () => overrideEntry,
  placeSets: () => placeSets,
  provideCells: () => provideCells,
  pushEnvironmentLayer: () => pushEnvironmentLayer,
  pushedTouches: () => pushedTouches,
  resolvedVariant: () => resolvedVariant,
  rootEnvironment: () => rootEnvironment,
  slotsRead: () => slotsRead,
  stampEnvironment: () => stampEnvironment,
  withCapturedOverrides: () => withCapturedOverrides,
  withRunEnvironment: () => withRunEnvironment,
  withoutEnvironment: () => withoutEnvironment
});

// dist/src/host.js
var host_exports = {};
__export(host_exports, {
  colorToSrgb: () => colorToSrgb,
  decodeHostRecord: () => decodeHostRecord,
  isPlainInput: () => isPlainInput,
  measureInputSize: () => measureInputSize,
  measureRecord: () => measureRecord,
  measureValue: () => measureValue,
  measureValues: () => measureValues,
  ownHostValue: () => ownHostValue,
  readHostRecord: () => readHostRecord,
  readHostValue: () => readHostValue,
  readHostValues: () => readHostValues,
  requireHostList: () => requireHostList,
  requirePlainRecord: () => requirePlainRecord
});

// dist/src/evaluate.js
var evaluate_exports = {};
__export(evaluate_exports, {
  NxFragment: () => NxFragment,
  actionHandlerTypeName: () => actionHandlerTypeName,
  applyContentBinding: () => applyContentBinding,
  applyRecordUpdate: () => applyRecordUpdate,
  applyUpdate: () => applyUpdate,
  bindParameters: () => bindParameters,
  callFunction: () => callFunction,
  captureContent: () => captureContent,
  carryOrigin: () => carryOrigin,
  changedFields: () => changedFields,
  charge: () => charge,
  contentTypeName: () => contentTypeName,
  declarationContext: () => declarationContext,
  describeValue: () => describeValue,
  diffRecords: () => diffRecords,
  engineLimit: () => engineLimit,
  evalNode: () => evalNode,
  evalPlain: () => evalPlain,
  evaluate: () => evaluate,
  evaluateFunction: () => evaluateFunction,
  force: () => force,
  forceHeld: () => forceHeld,
  forcing: () => forcing,
  functionRecord: () => functionRecord,
  handlerInvocationTypeName: () => handlerInvocationTypeName,
  holdsFragment: () => holdsFragment,
  instanceOrigins: () => instanceOrigins,
  integerRange: () => integerRange,
  internal: () => internal,
  isEmptyValue: () => isEmptyValue,
  isFunctionReference: () => isFunctionReference,
  isObject: () => isObject,
  mergeUpdates: () => mergeUpdates,
  normalizeFields: () => normalizeFields,
  normalizeValue: () => normalizeValue,
  noteRenderSlot: () => noteRenderSlot,
  openContent: () => openContent,
  originated: () => originated,
  placeOutput: () => placeOutput,
  readNamedHostArguments: () => readNamedHostArguments,
  requireObject: () => requireObject,
  resolveReference: () => resolveReference,
  sameHandler: () => sameHandler,
  settleState: () => settleState,
  settleValue: () => settleValue,
  takenBranch: () => takenBranch
});

// dist/src/link.js
var link_exports = {};
__export(link_exports, {
  NX_PRELUDE_MODULE_IDENTITY: () => NX_PRELUDE_MODULE_IDENTITY,
  declarationAtOrigin: () => declarationAtOrigin,
  declarationKey: () => declarationKey,
  linkNxIrProgram: () => linkNxIrProgram,
  prepareNxIrProgram: () => prepareNxIrProgram,
  programOf: () => programOf,
  tryLinkNxIrProgram: () => tryLinkNxIrProgram,
  tryPrepareNxIrProgram: () => tryPrepareNxIrProgram
});

// dist/src/prelude-image.js
var NX_PRELUDE_IMAGE_BASE64 = "TlhJUgYAAAB4AgAABwAAAAAAAABkAAAAwAAAAAEAAAAkAQAALAAAAAIAAABQAQAAIAAAAAMAAABwAQAACAAAAAQAAAB4AQAACAAAAAUAAACAAQAA6AAAAAcAAABoAgAAEAAAAA0AAAAAAAAABQAAAAoAAAAQAAAAEwAAAB8AAAAmAAAAMgAAAEAAAABOAAAATwAAAF8AAABwAAAAggAAAFJhbmdlc3RhcnRvYmplY3RlbmRlbmRJbmNsdXNpdmVib29sZWFuUmFuZ2UuVXBkYXRlUmFuZ2UuUHJvcGVydHlAbngvcHJlbHVkZS5ueDFueC1pci1ydW50aW1lLXYydXBkYXRlLXJlY29yZHMtdjFwcm9wZXJ0eS11bmlvbnMtdjEAAAoAAAACAAAACwAAAAwAAAABAAAACAAAAAkAAACguM94XkHRNAAAAAAAAAAAAgAAAAAAAAACAAAABAAAAAAAAAACAAAAAAAAAAUAAAAAAAAAAAAAAAAAAAAAAAAAAwAAAAAAAAATAAAAJgAAADUAAAACAAAAAAAAAAMAAAABAAAAAAAAAP////8CAAAAAwAAAAAAAAD/////AgAAAAQAAAABAAAA/////wIAAAAAAAAAAAAAAP//////////AgAAAAYAAAADAAAAAQAAAAAAAAD/////AAAAAAMAAAAAAAAA/////wAAAAAEAAAAAQAAAP////8AAAAAAAAAAAAAAAAAAAAAAAAAAAQAAAAHAAAAAwAAAAEAAAAAAAAAAQAAAAMAAAAAAAAAAQAAAAQAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
var NX_PRELUDE_VERSION = "1";

// dist/src/link.js
var NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";
function declarationAtOrigin(program, origin) {
  const linked = program.modulesByIdentity.get(origin.module);
  if (linked === void 0) {
    return void 0;
  }
  const image = linked.module.artifact;
  for (let index = 0; index < image.entryCount("nodes"); index += 1) {
    const span = image.nodeSpan(index);
    if (span?.[0] !== origin.start || span[1] !== origin.end) {
      continue;
    }
    const entry = image.entry("nodes", index);
    if (entry[0] === nodeKinds.record || entry[0] === nodeKinds.component || entry[0] === nodeKinds.unionCase) {
      return linked.slots[entry[1]].module.declarationsByName.get(image.string(entry[2]));
    }
  }
  return void 0;
}
var preparedPrelude;
function builtInPrelude() {
  if (preparedPrelude !== void 0) {
    return { ok: true, value: preparedPrelude };
  }
  const decoded = tryDecodeBase64(NX_PRELUDE_IMAGE_BASE64);
  if (!decoded.ok) {
    return decoded;
  }
  const prepared = tryPrepareNxIrModule(decoded.value);
  if (prepared.ok) {
    preparedPrelude = prepared.value;
  }
  return prepared;
}
function tryDecodeBase64(encoded) {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  const body = encoded.replace(/=+$/u, "");
  const bytes = new Uint8Array(body.length * 3 >> 2);
  let written = 0;
  let group = 0;
  let held = 0;
  for (const character of body) {
    const value = alphabet.indexOf(character);
    if (value < 0) {
      return {
        ok: false,
        diagnostics: [
          diagnostic("nx-ir-prelude-image", `The built-in prelude image is not valid base64: '${character}'.`)
        ]
      };
    }
    group = group << 6 | value;
    held += 6;
    if (held >= 8) {
      held -= 8;
      bytes[written] = group >> held & 255;
      written += 1;
    }
  }
  return { ok: true, value: bytes.subarray(0, written) };
}
function linkNxIrProgram(entry, options) {
  const result = tryLinkNxIrProgram(entry, options);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}
function tryLinkNxIrProgram(entry, options) {
  const diagnostics = [];
  const modulesByIdentity = /* @__PURE__ */ new Map();
  const resolve = (identity) => {
    const supplied = options.resolve(identity);
    if (supplied !== void 0 || identity !== NX_PRELUDE_MODULE_IDENTITY) {
      return supplied;
    }
    const prelude = builtInPrelude();
    if (prelude.ok) {
      return prelude.value;
    }
    diagnostics.push(diagnostic("nx-ir-prelude-image", `The built-in prelude could not be prepared: ${prelude.diagnostics.map((reported) => reported.message).join(" ")}`));
    return void 0;
  };
  const link = (module) => {
    const existing = modulesByIdentity.get(module.identity);
    if (existing !== void 0) {
      return existing;
    }
    const slots = [];
    const linked = { module, slots };
    modulesByIdentity.set(module.identity, linked);
    slots.push(linked);
    module.artifact.modules.slice(1).forEach((entryTable, offset) => {
      const slot = offset + 1;
      const resolved = resolve(entryTable.identity);
      if (resolved === void 0) {
        diagnostics.push(diagnostic("nx-ir-link-missing-module", `Module '${module.identity}' links against '${entryTable.identity}', which the resolver did not supply.`));
        slots.push(linked);
        return;
      }
      if (resolved.identity !== entryTable.identity) {
        diagnostics.push(diagnostic("nx-ir-link-identity", `The resolver answered '${entryTable.identity}' with a module whose identity is '${resolved.identity}'.`));
      }
      if (resolved.version !== entryTable.version && options.allowVersionMismatch !== true) {
        diagnostics.push(diagnostic("nx-ir-link-version", `Module '${module.identity}' was compiled against '${entryTable.identity}' version '${entryTable.version}', but the resolved module is version '${resolved.version}'.`));
      }
      for (const name of module.externalReferences.get(slot) ?? []) {
        if (!resolved.declarationsByName.has(name)) {
          diagnostics.push(diagnostic("nx-ir-link-missing-declaration", `Module '${module.identity}' references '${name}' in '${entryTable.identity}', which does not declare it.`));
        }
      }
      slots.push(link(resolved));
    });
    return linked;
  };
  const linkedEntry = link(entry);
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  checkTemplates(modulesByIdentity.values(), diagnostics);
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  return {
    ok: true,
    value: {
      entry: linkedEntry,
      modulesByIdentity,
      functionEntrypoints: entry.functionEntrypoints,
      componentEntrypoints: entry.componentEntrypoints,
      nominalShapesFor: (discriminator) => nominalShapesFor(modulesByIdentity, discriminator)
    }
  };
}
var checkedTemplates = /* @__PURE__ */ new WeakMap();
function checkTemplates(modules, diagnostics) {
  let names;
  let read;
  const images = /* @__PURE__ */ new Map();
  const linkedOf = /* @__PURE__ */ new Map();
  const imageOf = (linked) => {
    let image = images.get(linked);
    if (image === void 0) {
      names ??= new Names();
      image = new ImageModule(linked.module.artifact, names);
      images.set(linked, image);
      linkedOf.set(image, linked);
    }
    return image;
  };
  for (const linked of modules) {
    const section = linked.module.artifact.templatesSection;
    if (section === void 0 || section.linked.length === 0 && section.aliased.length === 0) {
      continue;
    }
    read = [];
    for (let slot = 1; slot < linked.slots.length; slot += 1) {
      const library = linked.slots[slot];
      read.push(library);
      for (let inner = 1; inner < library.slots.length; inner += 1) {
        read.push(library.slots[inner]);
      }
    }
    const passed = checkedTemplates.get(linked.module);
    if (passed !== void 0 && passed.length === read.length && passed.every((module, index) => module.deref() === read[index].module)) {
      continue;
    }
    const error = checkLinkedTemplates(imageOf(linked), (from, slot) => {
      const target = linkedOf.get(from)?.slots[slot];
      return target === void 0 ? void 0 : imageOf(target);
    });
    if (error !== void 0) {
      const declaration = error.declaration === void 0 ? "" : ` about '${error.declaration}'`;
      diagnostics.push(diagnostic("nx-ir-templates-link", `Module '${linked.module.identity}' was compiled against other declarations than the ones it is linked with. What a template assumes${declaration} does not hold: ${error.message}.`));
    } else {
      checkedTemplates.set(linked.module, read.map((library) => new WeakRef(library.module)));
    }
  }
}
function nominalShapesFor(modulesByIdentity, discriminator) {
  const shapes = [];
  for (const linked of modulesByIdentity.values()) {
    for (const skeleton of linked.module.nominalShapeSkeletons.get(discriminator) ?? []) {
      shapes.push({
        discriminator: skeleton.discriminator,
        declaration: `${linked.module.identity}::${skeleton.declarationName}`,
        fields: skeleton.fields,
        bases: skeleton.bases.map((base) => declarationKey(linked, base)),
        isAbstract: skeleton.isAbstract,
        linked
      });
    }
  }
  return shapes;
}
function prepareNxIrProgram(input) {
  const result = tryPrepareNxIrProgram(input);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}
function tryPrepareNxIrProgram(input) {
  const prepared = tryPrepareNxIrModule(input);
  if (!prepared.ok) {
    return prepared;
  }
  return tryLinkNxIrProgram(prepared.value, { resolve: () => void 0 });
}
function declarationKey(linked, reference) {
  const target = linked.slots[reference.slot] ?? linked;
  return `${target.module.identity}::${reference.name}`;
}
function programOf(program) {
  if ("entry" in program) {
    return program;
  }
  if (program.artifact.modules.length > 1) {
    fail("nx-ir-unlinked", `Module '${program.identity}' names ${program.artifact.modules.length - 1} other module(s) in its table and must be linked with linkNxIrProgram before it is evaluated.`);
  }
  return linkNxIrProgram(program, { resolve: () => void 0 });
}

// dist/src/lifecycle.js
var lifecycle_exports = {};
__export(lifecycle_exports, {
  applyComponentStatePatch: () => applyComponentStatePatch,
  budgeted: () => budgeted,
  canonicalizeRendered: () => canonicalizeRendered,
  constructComponentDescriptor: () => constructComponentDescriptor,
  dispatchComponentActions: () => dispatchComponentActions,
  evaluateComponent: () => evaluateComponent,
  handlerObject: () => handlerObject,
  initializeComponent: () => initializeComponent,
  invokeHandler: () => invokeHandler,
  isActionHandler: () => isActionHandler,
  isUpdateRecordFor: () => isUpdateRecordFor,
  lengthCost: () => lengthCost,
  madeHandlers: () => madeHandlers,
  normalizeComponentState: () => normalizeComponentState,
  propsFrame: () => propsFrame,
  reportedOutput: () => reportedOutput,
  resolveParentHandlersInProps: () => resolveParentHandlersInProps,
  splitHandlerProperties: () => splitHandlerProperties
});
function constructComponentDescriptor(program, name, props = {}, content = [], options = {}) {
  const measured = (input) => {
    measureRecord(input, props);
    measureValues(input, content);
  };
  return evaluate(options, measured, (evaluation) => {
    const readProps = readHostRecord(props, `${name} props`);
    const readContent = readHostValues(content, `${name} content`, (index) => `${name} content[${index}]`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const { fields: input, handlers } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, `${name} props`);
    const contentField = component.props.find((field) => field.isContent);
    applyContentBinding(input, contentField?.name, component.props, readContent, name, false);
    const normalized = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, input, [], `${name} props`, false, evaluation);
    return canonicalizeRendered({ $type: declaration.name, ...normalized, ...handlerObject(handlers) }, void 0, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation)).value;
  });
}
function initializeComponent(program, name, props = {}, options = {}) {
  const measured = (input) => {
    measureRecord(input, props);
    if (options.state !== void 0) {
      measureRecord(input, options.state);
    }
  };
  return evaluate(options, measured, (evaluation) => {
    const path = `${name} props`;
    const readProps = withoutEnvironment(readHostRecord(props, path));
    const readState = options.state === void 0 ? void 0 : readHostRecord(options.state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    if (component.isAbstract || component.body < 0) {
      fail("nx-ir-component", `Component '${name}' cannot be initialized because it has no body.`);
    }
    const resolved = resolveParentHandlersInProps(readProps, options.parent, path);
    const { fields, handlers: handlerProps } = splitHandlerProperties(linkedProgram.entry, declaration, resolved, path);
    const frame = [];
    const normalizedProps = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
    const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
    const state = settleState(output, component, readState === void 0 ? normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, {}, frame, `${name} state`, false, evaluation) : normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, { ...readState }, frame, `${name} state`, true, evaluation), frame);
    const { value: rendered, handlers } = reportedOutput(placeOutput(output, evalNode(component.body, {
      program: linkedProgram,
      linked: linkedProgram.entry,
      declaration,
      frame,
      evaluation,
      depth: 0
    })), 1, output);
    chargeWrittenFields(state, output);
    const instance = freezeInstance({
      component: name,
      declaration,
      props: normalizedProps,
      handlerProps,
      state,
      handlers,
      generation: 1
    });
    if (evaluation.origins !== void 0) {
      instanceOrigins.set(instance, evaluation.origins);
    }
    return { rendered, state: { ...state }, instance };
  });
}
function evaluateComponent(program, name, props, state, options = {}) {
  const measured = (input) => {
    measureRecord(input, props);
    measureRecord(input, state);
  };
  return evaluate(options, measured, (evaluation) => {
    const path = `${name} props`;
    const readProps = withoutEnvironment(readHostRecord(props, path));
    const readState = readHostRecord(state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    if (component.isAbstract || component.body < 0) {
      fail("nx-ir-component", `Component '${name}' cannot be evaluated because it has no body.`);
    }
    const { fields } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, path);
    const frame = [];
    normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
    const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
    settleState(output, component, normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, frame, `${name} state`, true, evaluation), frame);
    return {
      rendered: reportedOutput(placeOutput(output, evalNode(component.body, {
        program: linkedProgram,
        linked: linkedProgram.entry,
        declaration,
        frame,
        evaluation,
        depth: 0
      })), void 0, output).value
    };
  });
}
function dispatchComponentActions(program, instance, batch, options = {}) {
  return evaluate(options, (input) => measureValues(input, batch), (evaluation) => {
    const fresh = evaluation.origins !== void 0 || instanceOrigins.has(instance);
    const entries = readHostValues(batch, "the dispatched batch", (index) => `dispatch entry ${index}`, fresh);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    return dispatchBatch(linkedProgram, instance, entries, evaluation);
  });
}
function dispatchBatch(linkedProgram, instance, batch, evaluation) {
  const { declaration, component } = componentDeclaration(linkedProgram, instance.component);
  if (declaration !== instance.declaration) {
    fail("nx-ir-component", `The instance of '${instance.component}' was initialized by another program.`);
  }
  const linked = linkedProgram.entry;
  const ownerKey = `${linked.module.identity}::${declaration.name}`;
  const stateKey = component.stateRecord === void 0 ? void 0 : declarationKey(linked, component.stateRecord);
  const lineage = instanceOrigins.get(instance);
  if (lineage !== void 0) {
    evaluation.origins = lineage;
  }
  let working = { ...instance.state };
  const effects = [];
  batch.forEach((entry, index) => {
    const path = `dispatch entry ${index}`;
    const object = requireObject(entry, path);
    if (object.$type === handlerInvocationTypeName) {
      const token = object.token;
      if (typeof token !== "string") {
        fail("nx-ir-boundary-type", `Expected ${path} to carry a string 'token' read from rendered output.`);
      }
      const handler2 = instance.handlers.get(token);
      if (handler2 === void 0) {
        fail("nx-ir-handler-token", `Unknown handler token '${token}' for the '${instance.component}' instance.`);
      }
      const owned = handler2.owner === ownerKey;
      const results = invokeHandler(linkedProgram, handler2, requireObject(object.action, `${path}.action`), owned ? { component, state: working } : void 0, evaluation);
      for (const result of results) {
        if (owned && stateKey !== void 0 && isUpdateRecordFor(result, linkedProgram, stateKey)) {
          working = patchComponentState(linkedProgram, linked, declaration, component, working, result, evaluation);
        } else {
          effects.push(result);
        }
      }
      return;
    }
    const typeName = object.$type;
    if (typeof typeName !== "string") {
      fail("nx-ir-boundary-type", `Expected ${path} to be an action record with a '$type' discriminator.`);
    }
    const emit = component.emits.find((candidate) => resolveReference(linked, candidate.action.slot, candidate.action.name).declaration.name === typeName);
    if (emit === void 0) {
      fail("nx-ir-component-action", `Component '${instance.component}' does not emit '${typeName}'.`);
    }
    const action = normalizeActionInput(linkedProgram, resolveReference(linked, emit.action.slot, emit.action.name), object, `${typeName} action`, evaluation);
    const handler = instance.handlerProps.get(handlerPropertyName(emit.name));
    if (handler !== void 0) {
      for (const effect of invokeHandler(linkedProgram, handler, action, void 0, evaluation)) {
        effects.push(effect);
      }
    }
  });
  const frame = [];
  component.props.forEach((field, index) => {
    frame[index] = instance.props[field.name] ?? [];
  });
  component.state.forEach((field, index) => {
    frame[component.props.length + index] = working[field.name] ?? [];
  });
  const generation = instance.generation + 1;
  const output = declarationContext(linkedProgram, linked, declaration, evaluation);
  const { value: rendered, handlers } = reportedOutput(placeOutput(output, evalNode(component.body, { program: linkedProgram, linked, declaration, frame, evaluation, depth: 0 })), generation, output);
  const writtenEffects = effects.map((effect) => canonicalizeRendered(effect, void 0, output).value);
  chargeWrittenFields(working, output);
  const next = freezeInstance({
    component: instance.component,
    declaration,
    props: instance.props,
    handlerProps: instance.handlerProps,
    state: working,
    handlers,
    generation
  });
  if (evaluation.origins !== void 0) {
    instanceOrigins.set(next, evaluation.origins);
  }
  return {
    rendered,
    effects: writtenEffects,
    state: { ...working },
    instance: next
  };
}
function normalizeComponentState(program, name, state, options = {}) {
  return evaluate(options, (input) => measureRecord(input, state), (evaluation) => {
    const readState = readHostRecord(state, `${name} state`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const normalized = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, propsFrame(component), `${name} state`, true, evaluation);
    chargeWrittenFields(normalized, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
    return normalized;
  });
}
function propsFrame(component) {
  return new Array(component.props.length);
}
function applyComponentStatePatch(program, name, currentState, patch, options = {}) {
  const measured = (input) => {
    measureRecord(input, currentState);
    measureRecord(input, patch);
  };
  return evaluate(options, measured, (evaluation) => {
    const readState = readHostRecord(currentState, `${name} state`);
    const readPatch = readHostRecord(patch, `${name} state patch`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const { declaration, component } = componentDeclaration(linkedProgram, name);
    const patched = patchComponentState(linkedProgram, linkedProgram.entry, declaration, component, readState, readPatch, evaluation);
    chargeWrittenFields(patched, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
    return patched;
  });
}
function patchComponentState(program, linked, declaration, component, currentState, patch, evaluation) {
  const name = declaration.name;
  const { $type: discriminator, ...fields } = patch;
  const expectedUpdate = `${name}.State.Update`;
  if (discriminator !== void 0 && discriminator !== expectedUpdate) {
    fail("nx-ir-state-patch", `Cannot apply '${String(discriminator)}' to ${name} state; only '${expectedUpdate}' patches it.`);
  }
  const known2 = new Set(component.state.map((field) => field.name));
  for (const key of Object.keys(fields)) {
    if (!known2.has(key)) {
      fail("nx-ir-state-field", `Unknown ${name} state field '${key}'.`);
    }
  }
  return normalizeFields(program, linked, declaration, component.state, { ...currentState, ...fields }, propsFrame(component), `${name} state`, true, evaluation);
}
function componentDeclaration(program, name) {
  const declaration = program.componentEntrypoints.get(name);
  if (declaration === void 0 || declaration.kind.tag !== "component") {
    fail("nx-ir-component", `Component '${name}' was not found.`);
  }
  return { declaration, component: declaration.kind };
}
function handlerPropertyName(emit) {
  return `on${emit}`;
}
function handlerObject(handlers) {
  const output = {};
  for (const [name, handler] of handlers) {
    output[name] = internal(handler);
  }
  return output;
}
function splitHandlerProperties(linked, declaration, input, path) {
  const component = declaration.kind;
  if (component.tag !== "component") {
    fail("nx-ir-component", `'${declaration.name}' is not a component.`);
  }
  const componentKey = `${linked.module.identity}::${declaration.name}`;
  const emitsByProperty = new Map(component.emits.map((emit) => [handlerPropertyName(emit.name), emit]));
  const fields = {};
  const handlers = /* @__PURE__ */ new Map();
  for (const [key, value] of Object.entries(input)) {
    const emit = emitsByProperty.get(key);
    if (emit === void 0) {
      if (isActionHandler(value)) {
        fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': '${declaration.name}' emits nothing a handler named '${key}' would answer.`);
      }
      fields[key] = value;
      continue;
    }
    if (isCanonicalActionHandler(value)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': an ActionHandler record names a handler only through a parent instance.`);
    }
    if (!isActionHandler(value)) {
      fail("nx-ir-type", `Expected ${path}.${key} to be an action handler for ${declaration.name}.${emit.name}.`);
    }
    if (value.component !== componentKey || value.emit !== emit.name) {
      const [expected, got] = value.componentName === declaration.name ? [componentKey, value.component] : [declaration.name, value.componentName];
      fail("nx-ir-type", `Expected ${path}.${key} to be an action handler for ${expected}.${emit.name}, got one for ${got}.${value.emit}.`);
    }
    handlers.set(key, value);
  }
  return { fields, handlers };
}
function resolveParentHandlers(value, parent, path) {
  if (Array.isArray(value)) {
    return value.map((item, index) => resolveParentHandlers(item, parent, `${path}[${index}]`));
  }
  if (!isObject(value) || !isPlainRecord(value) || isActionHandler(value)) {
    return value;
  }
  if (isCanonicalActionHandler(value)) {
    if (parent === void 0) {
      fail("nx-ir-boundary-field", `Unknown field ${path}: an ActionHandler record names a handler only through a parent instance.`);
    }
    const token = value.token;
    const handler = typeof token === "string" ? parent.handlers.get(token) : void 0;
    if (handler === void 0) {
      fail("nx-ir-handler-token", `Unknown handler token '${String(token)}' at ${path} for the '${parent.component}' instance.`);
    }
    return internal(handler);
  }
  const output = {};
  for (const [key, item] of Object.entries(value)) {
    output[key] = resolveParentHandlers(item, parent, `${path}.${key}`);
  }
  return output;
}
function isPlainRecord(value) {
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}
function resolveParentHandlersInProps(props, parent, path) {
  return resolveParentHandlers(props, parent, path);
}
function canonicalizeRendered(value, generation, payer, report) {
  const handlers = /* @__PURE__ */ new Map();
  const paid = budgeted(payer);
  const path = report === void 0 ? void 0 : [];
  const walk = (item) => {
    if (paid !== void 0) {
      charge(paid, void 0, writtenCost(item));
    }
    if (Array.isArray(item)) {
      const output2 = [];
      for (let index = 0; index < item.length; index += 1) {
        path?.push(index);
        output2.push(walk(item[index]));
        path?.pop();
      }
      return output2;
    }
    if (!isObject(item)) {
      return item;
    }
    if (isActionHandler(item)) {
      const record = { $type: actionHandlerTypeName, action: item.action.declaration.name };
      if (generation !== void 0) {
        const token = `h${generation}-${handlers.size + 1}`;
        handlers.set(token, item);
        record.token = token;
      }
      return record;
    }
    if (isFunctionReference(item)) {
      return functionRecord(item);
    }
    if (report !== void 0) {
      const origin = report.origins.get(item);
      const span = origin?.linked.module.artifact.nodeSpan(origin.node);
      if (origin !== void 0 && span !== void 0) {
        const pointer = path.map((segment) => `/${typeof segment === "number" ? segment : pointerToken(segment)}`).join("");
        const callSites = origin.callSites?.flatMap((site) => {
          const span2 = site.linked.module.artifact.nodeSpan(site.node);
          return span2 === void 0 ? [] : [{ module: site.linked.module.identity, start: span2[0], end: span2[1] }];
        });
        report.entries.push({
          path: pointer,
          module: origin.linked.module.identity,
          start: span[0],
          end: span[1],
          ...callSites === void 0 ? {} : { callSites }
        });
      }
    }
    const canonical = /* @__PURE__ */ new Map();
    for (const key of Object.keys(item).sort()) {
      if (key === "$type") {
        canonical.set(key, item[key]);
        continue;
      }
      path?.push(key);
      canonical.set(key, walk(item[key]));
      path?.pop();
    }
    const isUpdate = typeof item.$type === "string" && item.$type.endsWith(".Update");
    const output = {};
    for (const key of Object.keys(item)) {
      const value2 = canonical.get(key);
      output[key] = isUpdate && key !== "$type" && isEmptyValue(value2) ? null : value2;
    }
    return output;
  };
  return { value: walk(value), handlers };
}
function pointerToken(name) {
  return name.replaceAll("~", "~0").replaceAll("/", "~1");
}
function reportedOutput(value, generation, payer) {
  const evaluation = payer.evaluation;
  const origins = evaluation.origins;
  return canonicalizeRendered(value, generation, payer, evaluation.recording && origins !== void 0 ? { origins, entries: evaluation.entries } : void 0);
}
function writtenCost(item) {
  if (typeof item === "string") {
    return 1 + lengthCost(item);
  }
  if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
    return 1;
  }
  let cost = 1;
  for (const key of Object.keys(item)) {
    const text = key === "$type" ? item.$type : key;
    if (typeof text === "string") {
      cost += lengthCost(text);
    }
  }
  return cost;
}
function lengthCost(text) {
  return Math.floor(text.length / TEXT_UNITS);
}
function budgeted(context) {
  return context === void 0 || context.evaluation.maxOperations === void 0 ? void 0 : context;
}
function chargeWrittenFields(fields, payer) {
  if (payer.evaluation.maxOperations === void 0) {
    return;
  }
  const walk = (item) => {
    charge(payer, void 0, writtenCost(item));
    if (Array.isArray(item)) {
      item.forEach(walk);
      return;
    }
    if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
      return;
    }
    for (const key of Object.keys(item)) {
      if (key !== "$type") {
        walk(item[key]);
      }
    }
  };
  for (const key of Object.keys(fields)) {
    walk(fields[key]);
  }
}
function freezeInstance(instance) {
  Object.freeze(instance.props);
  Object.freeze(instance.state);
  return Object.freeze(instance);
}
function normalizeActionInput(program, action, input, path, evaluation) {
  const expected = action.declaration.name;
  const kind = action.declaration.kind;
  if (kind.tag !== "record") {
    fail("nx-ir-type", `'${expected}' is not an action record.`);
  }
  const { $type: discriminator, ...rest } = input;
  if (discriminator !== void 0 && discriminator !== expected) {
    fail("nx-ir-type", `Expected ${path} to be a '${expected}' action, got '${String(discriminator)}'.`);
  }
  return carryOrigin({ $type: expected, ...normalizeFields(program, action.linked, action.declaration, kind.fields, rest, [], path, false, evaluation) }, input, evaluation);
}
function invokeHandler(program, handler, action, live, evaluation) {
  const label = `${handler.componentName}.${handler.emit}`;
  const expected = handler.action.declaration.name;
  if (action.$type !== expected) {
    fail("nx-ir-type", `Expected an action of type '${expected}' for handler ${label}, got '${String(action.$type)}'.`);
  }
  const normalizedAction = normalizeActionInput(program, handler.action, action, `${label} action`, evaluation);
  const frame = handler.captured.slice();
  if (live !== void 0) {
    live.component.state.forEach((field, index) => {
      frame[live.component.props.length + index] = live.state[field.name] ?? [];
    });
  }
  frame[handler.actionSlot] = normalizedAction;
  const context = {
    program,
    linked: handler.linked,
    declaration: handler.declaration,
    frame,
    evaluation,
    depth: 0
  };
  const result = withCapturedOverrides(context, handler.body, handler.environment, () => settleValue(context, evalNode(handler.body, context)));
  const results = Array.isArray(result) ? result.slice() : [result];
  if (results.length === 0) {
    fail("nx-ir-handler-result", `Handler ${label} returned an empty list; a handler returns an action, an update record, or a list of them.`);
  }
  for (const item of results) {
    if (!isObject(item) || typeof item.$type !== "string") {
      fail("nx-ir-handler-result", `Handler ${label} returned ${JSON.stringify(item)}; a handler returns an action, an update record, or a list of them.`);
    }
  }
  return results;
}
function isUpdateRecordFor(value, program, stateKey) {
  if (!isObject(value) || typeof value.$type !== "string") {
    return false;
  }
  return program.nominalShapesFor(value.$type).some((shape) => {
    const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
    return declaration !== void 0 && declaration.kind.tag === "record" && declaration.kind.updateTarget !== void 0 && declarationKey(shape.linked, declaration.kind.updateTarget) === stateKey;
  });
}
var madeHandlers = /* @__PURE__ */ new WeakSet();
function isActionHandler(value) {
  return typeof value === "object" && value !== null && madeHandlers.has(value);
}
function isCanonicalActionHandler(value) {
  return isObject(value) && value.$type === actionHandlerTypeName;
}

// dist/src/evaluate.js
var rangeTypeName = "Range";
var actionHandlerTypeName = "ActionHandler";
var handlerInvocationTypeName = "ActionHandlerInvocation";
var functionTypeName = "Function";
function integerRange(value) {
  if (!isObject(value)) {
    return void 0;
  }
  const record = value;
  if (record["$type"] !== rangeTypeName) {
    return void 0;
  }
  const start = record["start"];
  const end = record["end"];
  const endInclusive = record["endInclusive"];
  if (typeof start !== "number" || typeof end !== "number" || typeof endInclusive !== "boolean" || !Number.isSafeInteger(start) || !Number.isSafeInteger(end)) {
    return void 0;
  }
  const count = end > start ? end - start + (endInclusive ? 1 : 0) : end === start && endInclusive ? 1 : 0;
  return { start, count };
}
function evaluateFunction(program, name, args = [], options = {}) {
  return evaluate(options, (input) => measureValues(input, args), (evaluation) => {
    requireHostList(args, `the arguments of '${name}'`);
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const declaration = linkedProgram.functionEntrypoints.get(name);
    if (declaration === void 0 || declaration.kind.tag !== "function") {
      fail("nx-ir-missing-entrypoint", `Function entrypoint '${name}' was not found.`);
    }
    requireArgumentCount(declaration.name, declaration.kind.params, args.length);
    const read = readHostArguments(args, declaration.kind.params, evaluation);
    const result = invokeFunction(linkedProgram, linkedProgram.entry, declaration, read, evaluation, 0, true);
    return entryResult(declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation), result);
  });
}
function noteRenderSlot(evaluation, slot, propsOnly) {
  if (propsOnly && slot >= evaluation.renderState[0] && slot < evaluation.renderState[1]) {
    return;
  }
  evaluation.renderRead[slot] = true;
}
var NxFragment = class _NxFragment {
  linked;
  declaration;
  depth;
  node;
  template;
  tnode;
  typeName;
  isData;
  frame;
  around;
  environment;
  stamps;
  ns;
  deferred;
  scope;
  through;
  constructor(linked, declaration, depth, node, template, tnode, typeName, isData, frame, around, environment2, stamps, ns, deferred, scope, through = false) {
    this.linked = linked;
    this.declaration = declaration;
    this.depth = depth;
    this.node = node;
    this.template = template;
    this.tnode = tnode;
    this.typeName = typeName;
    this.isData = isData;
    this.frame = frame;
    this.around = around;
    this.environment = environment2;
    this.stamps = stamps;
    this.ns = ns;
    this.deferred = deferred;
    this.scope = scope;
    this.through = through;
  }
  /** The fragment as a value the evaluator carries. */
  get value() {
    return this;
  }
  /** The fragment with other stamps or another `deferred`. */
  with(change) {
    return new _NxFragment(this.linked, this.declaration, this.depth, this.node, this.template, this.tnode, this.typeName, this.isData, change.frame ?? this.frame, this.around, this.environment, change.stamps ?? this.stamps, this.ns, change.deferred ?? this.deferred, this.scope, this.through);
  }
};
function force(context, value) {
  return value instanceof NxFragment ? context.evaluation.engine.forced(context, value) : value;
}
function holdsFragment(value) {
  if (value instanceof NxFragment) {
    return true;
  }
  if (Array.isArray(value)) {
    return value.some(holdsFragment);
  }
  if (isObject(value) && Object.getPrototypeOf(value) === Object.prototype && !isActionHandler(value)) {
    for (const key in value) {
      if (holdsFragment(value[key])) {
        return true;
      }
    }
  }
  return false;
}
function forceHeld(context, value, deferred) {
  if (context.evaluation.engine === void 0 || !holdsFragment(value)) {
    return value;
  }
  if (value instanceof NxFragment) {
    if (value.deferred !== void 0 && !deferred) {
      return value.frame.some(holdsFragment) ? value.with({ frame: value.frame.map((captured) => captured === void 0 ? captured : forceHeld(context, captured, false)) }).value : value;
    }
    return forceHeld(context, force(context, value), deferred);
  }
  if (Array.isArray(value)) {
    return value.map((item) => forceHeld(context, item, deferred));
  }
  const forced = {};
  for (const [key, field] of Object.entries(value)) {
    forced[key] = forceHeld(context, field, deferred);
  }
  return carryOrigin(forced, value, context.evaluation);
}
function forcing(evaluation, work) {
  const engine = evaluation.engine;
  if (engine === void 0) {
    return work();
  }
  engine.forcing += 1;
  try {
    return work();
  } finally {
    engine.forcing -= 1;
  }
}
var instanceOrigins = /* @__PURE__ */ new WeakMap();
function originated(record, context, nodeIndex) {
  const evaluation = context.evaluation;
  if (evaluation.recording) {
    evaluation.origins.set(record, {
      linked: context.linked,
      node: nodeIndex,
      ...evaluation.callSites === void 0 ? {} : { callSites: evaluation.callSites.slice().reverse() }
    });
  }
  return record;
}
function carryOrigin(record, from, evaluation) {
  const origins = evaluation.origins;
  if (origins !== void 0) {
    const origin = origins.get(from);
    if (origin !== void 0) {
      origins.set(record, origin);
    }
  }
  return record;
}
function engineLimit(error) {
  return new NxIrRuntimeError([
    {
      severity: "error",
      code: "nx-ir-resource-limit",
      message: `The evaluation reached a limit of the JavaScript engine: ${error.message}`,
      limit: { name: "engine" }
    }
  ]);
}
function evaluate(options, input, run) {
  let refusal;
  const cleared = (clear) => {
    try {
      return clear();
    } catch (error) {
      refusal ??= error;
      return void 0;
    }
  };
  const usage = cleared(() => clearedUsage(options.usage));
  const origins = cleared(() => clearedOrigins(options.origins));
  if (refusal !== void 0) {
    throw refusal;
  }
  const maxOperations = options.maxOperations;
  if (maxOperations !== void 0 && !(Number.isSafeInteger(maxOperations) && maxOperations >= 0)) {
    fail("nx-ir-options", `The maxOperations option must be a non-negative safe integer, got ${String(maxOperations)}.`);
  }
  const maxInputSize = options.maxInputSize;
  if (maxInputSize !== void 0 && !(Number.isSafeInteger(maxInputSize) && maxInputSize >= 0)) {
    fail("nx-ir-options", `The maxInputSize option must be a non-negative safe integer, got ${String(maxInputSize)}.`);
  }
  const evaluation = {
    maxCallDepth: options.maxCallDepth ?? NX_DEFAULT_MAX_CALL_DEPTH,
    maxRangeLength: options.maxRangeLength ?? NX_DEFAULT_MAX_RANGE_LENGTH,
    maxOperations,
    remaining: maxOperations ?? Infinity,
    nesting: 0,
    defaultFailed: false,
    origins: origins === void 0 ? void 0 : /* @__PURE__ */ new WeakMap(),
    recording: origins !== void 0,
    entries: [],
    callSites: origins?.includeCallSites === true ? [] : void 0,
    environment: options.environment ?? rootEnvironment,
    env: newEnvironmentState(),
    engine: void 0,
    renderFrame: void 0,
    renderRead: [],
    renderState: [0, 0]
  };
  if (!(evaluation.environment instanceof NxEnvironment)) {
    fail("nx-ir-options", "The environment option must be an environment made with environment(values).");
  }
  let inputSize;
  try {
    if (maxInputSize !== void 0) {
      const measure = { size: 0, limit: maxInputSize };
      input(measure);
      if (measure.size > maxInputSize) {
        failLimit({ name: "maxInputSize", value: maxInputSize }, `The call's input is larger than its limit of ${maxInputSize}.`);
      }
      inputSize = measure.size;
    }
    const result = run(evaluation);
    if (origins !== void 0) {
      try {
        origins.entries = evaluation.entries;
      } catch {
      }
    }
    return result;
  } catch (error) {
    if (error instanceof RangeError) {
      throw engineLimit(error);
    }
    throw error;
  } finally {
    if (usage !== void 0) {
      try {
        if (maxOperations !== void 0) {
          usage.operations = maxOperations - evaluation.remaining;
        }
        if (inputSize !== void 0) {
          usage.inputSize = inputSize;
        }
      } catch {
      }
    }
  }
}
function clearedUsage(usage) {
  if (usage === void 0) {
    return void 0;
  }
  if (typeof usage !== "object" || usage === null) {
    fail("nx-ir-options", `The usage option must be an object the runtime can write to, got ${usage === null ? "null" : typeof usage}.`);
  }
  const sink = usage;
  try {
    sink.operations = 0;
    sink.inputSize = 0;
    delete sink.operations;
    delete sink.inputSize;
    delete sink.fuel;
  } catch {
    fail("nx-ir-options", "The usage option must be an object the runtime can write to: its members could not be set and removed.");
  }
  return sink;
}
function clearedOrigins(origins) {
  if (origins === void 0) {
    return void 0;
  }
  if (typeof origins !== "object" || origins === null) {
    fail("nx-ir-options", `The origins option must be an object the runtime can write to, got ${origins === null ? "null" : typeof origins}.`);
  }
  const sink = origins;
  try {
    sink.entries = [];
  } catch {
    fail("nx-ir-options", "The origins option must be an object the runtime can write to: its entries could not be set.");
  }
  if (sink.includeCallSites !== void 0 && typeof sink.includeCallSites !== "boolean") {
    fail("nx-ir-options", "The origins includeCallSites option must be a boolean.");
  }
  return sink;
}
function charge(context, nodeIndex, amount) {
  if ((context.evaluation.remaining -= amount) < 0) {
    budgetExhausted(context, nodeIndex, amount);
  }
}
function declarationContext(program, linked, declaration, evaluation) {
  return { program, linked, declaration, frame: [], evaluation, depth: 0 };
}
function budgetExhausted(context, nodeIndex, amount) {
  context.evaluation.remaining += amount;
  const budget = context.evaluation.maxOperations;
  failLimit({ name: "maxOperations", value: budget }, `The evaluation exceeded its budget of ${budget} operations.`, context, nodeIndex);
}
var FunctionReferenceValue = class {
  $nxKind = "functionReference";
  linked;
  declaration;
  constructor(linked, declaration) {
    this.linked = linked;
    this.declaration = declaration;
  }
  toJSON() {
    return functionRecord(this);
  }
};
function functionRecord(reference) {
  return { $type: functionTypeName, module: reference.linked.module.identity, name: reference.declaration.name };
}
function asFunctionRecord(value) {
  if (!isObject(value) || value.$type !== functionTypeName) {
    return void 0;
  }
  const { module, name } = value;
  if (typeof module !== "string" || typeof name !== "string") {
    return void 0;
  }
  return { module, name };
}
function resolveFunctionRecord(program, record, path) {
  const linked = program.modulesByIdentity.get(record.module);
  if (linked === void 0) {
    fail("nx-ir-function-value", `${path} names function '${record.name}' of module '${record.module}', which the program does not link.`);
  }
  const declaration = linked.module.declarationsByName.get(record.name);
  if (declaration === void 0 || declaration.kind.tag !== "function") {
    fail("nx-ir-function-value", `${path} names function '${record.name}', which module '${record.module}' does not declare.`);
  }
  return new FunctionReferenceValue(linked, declaration);
}
function internal(value) {
  return value;
}
function resolveReference(linked, slot, name) {
  const target = linked.slots[slot];
  if (target === void 0) {
    fail("nx-ir-reference", `Module '${linked.module.identity}' has no module at slot ${slot}.`);
  }
  const declaration = target.module.declarationsByName.get(name);
  if (declaration === void 0) {
    fail("nx-ir-reference", `Module '${target.module.identity}' does not declare '${name}'.`);
  }
  return { linked: target, declaration };
}
function invokeFunction(program, linked, declaration, args, evaluation, depth, fromHost) {
  const maxCallDepth = evaluation.maxCallDepth;
  if (depth > maxCallDepth) {
    failLimit({ name: "maxCallDepth", value: maxCallDepth }, `Maximum NX IR call depth ${maxCallDepth} was exceeded.`);
  }
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${declaration.name}' is not a function.`);
  }
  const context = bindParameters(program, linked, declaration, args, evaluation, depth, fromHost);
  const result = evalNode(kind.body, context);
  return kind.result === void 0 ? result : normalizeValue(context, kind.result, result, `return value for '${declaration.name}'`);
}
function bindParameters(program, linked, declaration, args, evaluation, depth, fromHost) {
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${declaration.name}' is not a function.`);
  }
  requireArgumentCount(declaration.name, kind.params, args.length);
  const frame = [];
  const context = { program, linked, declaration, frame, evaluation, depth };
  const bind = (param, arg) => {
    let value;
    if (arg !== void 0) {
      value = param.isContent && Array.isArray(arg) ? bindContent(arg, context) : arg;
    } else if (param.default >= 0) {
      value = evalNode(param.default, context);
    } else if (param.isOptional) {
      value = [];
    } else {
      fail("nx-ir-arguments", `Function '${declaration.name}' requires argument '${param.name}'.`);
    }
    return normalizeValue(context, param.ty, value, param.name);
  };
  kind.params.forEach((param, index) => {
    const arg = args[index];
    if (!fromHost || arg === void 0 && param.default >= 0) {
      frame[index] = bind(param, arg);
      return;
    }
    try {
      frame[index] = bind(param, arg);
    } catch (error) {
      throw error instanceof NxIrRuntimeError ? namingArgument(error, param.name, evaluation) : error;
    }
  });
  return context;
}
function namingArgument(error, argument, evaluation) {
  if (evaluation.defaultFailed || !error.diagnostics.some((diagnostic2) => isAboutArgument(diagnostic2.code))) {
    return error;
  }
  return new NxIrRuntimeError(error.diagnostics.map((diagnostic2) => isAboutArgument(diagnostic2.code) ? { ...diagnostic2, argument } : diagnostic2));
}
function isAboutArgument(code) {
  return code === "nx-ir-arguments" || code === "nx-ir-function-value" || code.startsWith("nx-ir-boundary-");
}
function readHostArgument(value, name, evaluation) {
  try {
    return readHostValue(value, name);
  } catch (error) {
    throw error instanceof NxIrRuntimeError ? namingArgument(error, name, evaluation) : error;
  }
}
function requireArgumentCount(name, params, count) {
  if (count > params.length) {
    fail("nx-ir-arguments", `Function '${name}' expected at most ${params.length} arguments, got ${count}.`);
  }
}
function readHostArguments(args, params, evaluation) {
  return params.map((param, index) => {
    const arg = args[index];
    return arg === void 0 ? void 0 : readHostArgument(arg, param.name, evaluation);
  });
}
function readNamedHostArguments(args, params, evaluation) {
  requirePlainRecord(args, "the arguments callFunction is given");
  const declared = new Set(params.map((param) => param.name));
  for (const key of Object.keys(args)) {
    const value = args[key];
    if (!declared.has(key) && value !== void 0) {
      readHostValue(value, key);
    }
  }
  return params.map((param) => {
    const value = Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name] : void 0;
    return value === void 0 ? void 0 : readHostArgument(value, param.name, evaluation);
  });
}
function entryAt(context, index) {
  return context.linked.module.artifact.entry("nodes", index);
}
function nodesAt(context, entry, at) {
  const count = entry[at];
  const values = [];
  for (let position = at + 1; position < at + 1 + count; position += 1) {
    values.push(evalNode(entry[position], context));
  }
  return { values, next: at + 1 + count };
}
function contentAt(context, nodeIndex, entry, at) {
  return itemsAt(context, nodeIndex, entry, at);
}
function hasBodyAt(entry, at) {
  return entry[at] !== 0;
}
function itemsAt(context, nodeIndex, entry, at) {
  const count = entry[at];
  const items = [];
  for (let position = at + 1; position < at + 1 + count; position += 1) {
    evalItemInto(entry[position], context, nodeIndex, items);
  }
  return items;
}
function evalItemInto(index, context, builder, items) {
  const value = evalNode(index, context);
  if (Array.isArray(value)) {
    charge(context, builder, value.length);
    for (const item of value) {
      items.push(item);
    }
  } else {
    charge(context, builder, 1);
    items.push(value);
  }
}
function takenBranch(context, entry, index) {
  if (entry[0] === nodeKinds.if) {
    if (requireBoolean(context, index, evalNode(entry[1], context), "if condition")) {
      return entry[2];
    }
    return entry[3] === NX_IR_NONE ? void 0 : entry[3];
  }
  let scrutinee = evalNode(entry[1], context);
  let ran = false;
  const arms = entry[2];
  let position = 3;
  for (let arm = 0; arm < arms; arm += 1) {
    const patterns = entry[position];
    let matched = false;
    for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
      if (matched) {
        continue;
      }
      const node = entry[pattern];
      const kind = entryAt(context, node)[0];
      if (!ran && (kind === nodeKinds.record || kind === nodeKinds.unionCase || kind === nodeKinds.element || kind === nodeKinds.component)) {
        ran = true;
        scrutinee = runIfContent(context, index, force(context, scrutinee));
      }
      if (kind === nodeKinds.interval) {
        matched = intervalPatternMatches(context, scrutinee, node);
        continue;
      }
      let tested = evalPattern(context, node);
      if (context.evaluation.engine !== void 0 && !isEmptyValue(tested) && !(isObject(tested) && typeof tested.$type === "string")) {
        if (!(scrutinee instanceof NxFragment)) {
          scrutinee = forceHeld(context, scrutinee, false);
        }
        tested = forceHeld(context, tested, false);
      }
      matched = patternMatches(scrutinee, tested, context, node);
    }
    const body = entry[position + 1 + patterns];
    if (matched) {
      return body;
    }
    position += patterns + 2;
  }
  const otherwise = entry[position];
  return otherwise === NX_IR_NONE ? void 0 : otherwise;
}
function intervalPatternMatches(context, scrutinee, index) {
  const entry = entryAt(context, index);
  charge(context, index, 2);
  const item = Array.isArray(scrutinee) && scrutinee.length === 1 ? scrutinee[0] : scrutinee;
  return typeof item === "number" && intervalAdmits(constrainedInterval(context.linked.module.artifact, entry[1]), item);
}
function evalCheck(context, index, entry) {
  const value = evalNode(entry[1], context);
  const image = context.linked.module.artifact;
  const interval = constrainedInterval(image, entry[2]);
  const items = Array.isArray(value) ? value : [value];
  for (const item of items) {
    charge(context, index, 1);
    if (typeof item !== "number" || !intervalAdmits(interval, item)) {
      fail("nx-ir-constraint", `The value ${typeof item === "number" ? intervalNumberText(interval, item) : "that is not a number"} for '${image.string(entry[3])}' is outside its constraint ${intervalText(interval)}.`, context, index);
    }
  }
  return value;
}
function evalPattern(context, index) {
  const entry = entryAt(context, index);
  if (entry[0] === nodeKinds.unionCase) {
    const image = context.linked.module.artifact;
    const unionName = image.string(entry[2]);
    const caseName = image.string(entry[3]);
    const { declaration } = resolveReference(context.linked, entry[1], unionName);
    if (declaration.kind.tag === "union" && declaration.kind.cases.some((candidate) => candidate.name === caseName && !candidate.isConstant)) {
      charge(context, index, 1);
      return { $type: `${unionName}.${caseName}` };
    }
  }
  return evalNode(index, context);
}
function bindContent(values, context) {
  const items = [];
  for (const value of values) {
    if (Array.isArray(value)) {
      charge(context, void 0, Math.max(value.length, 1));
      for (const item of value) {
        items.push(item);
      }
    } else {
      charge(context, void 0, 1);
      items.push(value);
    }
  }
  return items;
}
function propertiesAt(context, entry, at) {
  const image = context.linked.module.artifact;
  const count = entry[at];
  const properties = {};
  let position = at + 1;
  for (let index = 0; index < count; index += 1) {
    const key = entry[position];
    const value = evalNode(entry[position + 1], context);
    if (image.string(key) === "$spread") {
      if (typeof value !== "object" || value === null || Array.isArray(value)) {
        fail("nx-ir-type", "Expected a property binding bag.");
      }
      for (const [name, binding] of Object.entries(value)) {
        if (name !== "$type")
          properties[name] = binding;
      }
    } else {
      properties[image.string(key)] = value;
    }
    position += 2;
  }
  return { properties, next: position };
}
function evalNode(index, context) {
  const evaluation = context.evaluation;
  if ((evaluation.remaining -= 1) < 0) {
    budgetExhausted(context, index, 1);
  }
  if (evaluation.nesting >= MAX_EXPRESSION_NESTING) {
    nestingExceeded(context, index);
  }
  evaluation.nesting += 1;
  const value = evaluation.engine === void 0 ? evalNodeKind(index, context) : evalAttached(index, context, evaluation.engine);
  evaluation.nesting -= 1;
  return value;
}
function evalAttached(index, context, engine) {
  if (engine.forcing === 0) {
    const made = engine.intercept(index, context);
    if (made !== void 0) {
      return made;
    }
  }
  return evalNodeKind(index, context);
}
function evalPlain(index, context) {
  const evaluation = context.evaluation;
  if (evaluation.nesting >= MAX_EXPRESSION_NESTING) {
    nestingExceeded(context, index);
  }
  evaluation.nesting += 1;
  const value = evalNodeKind(index, context);
  evaluation.nesting -= 1;
  return value;
}
function nestingExceeded(context, index) {
  failLimit({ name: "maxExpressionNesting", value: MAX_EXPRESSION_NESTING }, `Maximum NX IR expression nesting was exceeded: expressions nest more than ${MAX_EXPRESSION_NESTING} deep.`, context, index);
}
function evalNodeKind(index, context) {
  const entry = entryAt(context, index);
  const image = context.linked.module.artifact;
  switch (entry[0]) {
    case nodeKinds.bool:
      return entry[1] !== 0;
    case nodeKinds.string:
      return image.string(entry[1]);
    case nodeKinds.number:
      return evalConstant(context, entry[1], index);
    case nodeKinds.slot: {
      const slot = entry[1];
      if (context.frame === context.evaluation.renderFrame) {
        context.evaluation.renderRead[slot] = true;
      }
      if (slot >= context.frame.length || context.frame[slot] === void 0) {
        fail("nx-ir-slot", `Local slot '${image.string(entry[2])}' was not bound.`, context, index);
      }
      return context.frame[slot];
    }
    case nodeKinds.reference:
      return evalReference(context, entry[1], image.string(entry[2]), index);
    case nodeKinds.namedCall:
      return evalNamedCall(context, index, entry);
    case nodeKinds.binary: {
      const operator = binaryOperators[entry[1]];
      if (operator === "and" || operator === "or") {
        const left = requireBoolean(context, index, evalNode(entry[2], context), operator);
        if (left === (operator === "or")) {
          return left;
        }
        return requireBoolean(context, index, evalNode(entry[3], context), operator);
      }
      return evalBinary(context, index, operator, evalNode(entry[2], context), evalNode(entry[3], context));
    }
    case nodeKinds.text:
      return primitiveText(context, index, runIfContent(context, index, evalNode(entry[1], context)), image.string(entry[2]));
    case nodeKinds.unary: {
      const operand = evalNode(entry[2], context);
      switch (unaryOperators[entry[1]]) {
        case "neg":
          return -checkedNumber(context, index, operand, "neg");
        case "not":
          return !requireBoolean(context, index, operand, "not");
        default:
          fail("nx-ir-operator", `Unknown unary operator '${String(entry[1])}'.`, context, index);
      }
    }
    // eslint-disable-next-line no-fallthrough
    case nodeKinds.call:
      return evalCall(context, index, entry);
    case nodeKinds.standardColor: {
      const { values } = nodesAt(context, entry, 2);
      try {
        return nxStandardColor(entry[1], values);
      } catch (error) {
        const details = error;
        fail(details.code, details.message, context, index);
      }
    }
    case nodeKinds.standardMath: {
      const { values } = nodesAt(context, entry, 2);
      const args = values.map((value) => checkedNumber(context, index, value, "standardMath"));
      try {
        return nxStandardMath(entry[1], args);
      } catch (error) {
        const details = error;
        fail(details.code, details.message, context, index);
      }
    }
    case nodeKinds.intrinsic:
      return evalIntrinsic(context, index, entry);
    case nodeKinds.if:
    case nodeKinds.ifIs: {
      const body = takenBranch(context, entry, index);
      return body === void 0 ? [] : evalNode(body, context);
    }
    case nodeKinds.array:
      return itemsAt(context, index, entry, 1);
    case nodeKinds.for: {
      const iterable = evalNode(entry[5], context);
      const itemSlot = entry[1];
      const indexSlot = entry[3];
      const engine = context.evaluation.engine;
      if (!Array.isArray(iterable) && !isEmptyValue(iterable)) {
        context.frame[itemSlot] = iterable;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = 0;
        }
        engine?.iteration(context, index);
        return evalNode(entry[6], context);
      }
      const items = Array.isArray(iterable) ? iterable : [];
      const results = [];
      items.forEach((item, position) => {
        context.frame[itemSlot] = item;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = position;
        }
        engine?.iteration(context, index);
        evalItemInto(entry[6], context, index, results);
      });
      return results;
    }
    case nodeKinds.forRange: {
      const iterable = evalNode(entry[5], context);
      const range = integerRange(iterable);
      if (range === void 0) {
        fail("nx-ir-for", "For expression iterable must evaluate to a Range record with integer bounds.", context, index);
      }
      const limit = context.evaluation.maxRangeLength;
      if (range.count > limit) {
        failLimit({ name: "maxRangeLength", value: limit }, `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`, context, index);
      }
      const itemSlot = entry[1];
      const indexSlot = entry[3];
      const results = [];
      const engine = context.evaluation.engine;
      for (let position = 0; position < range.count; position += 1) {
        context.frame[itemSlot] = range.start + position;
        if (indexSlot !== NX_IR_NONE) {
          context.frame[indexSlot] = position;
        }
        engine?.iteration(context, index);
        evalItemInto(entry[6], context, index, results);
      }
      return results;
    }
    case nodeKinds.member:
      return readMember(context, index, runIfContent(context, index, force(context, evalNode(entry[1], context))), image.string(entry[2]));
    case nodeKinds.optionalMember: {
      const receiver = optionalItem(force(context, evalNode(entry[1], context)));
      return receiver === void 0 ? [] : readMember(context, index, runIfContent(context, index, receiver), image.string(entry[2]));
    }
    case nodeKinds.exists:
      return !isEmptyValue(evalNode(entry[1], context));
    case nodeKinds.check:
      return evalCheck(context, index, entry);
    // The reader refuses an image whose interval node is outside a pattern list, and a pattern
    // list tests one without evaluating it.
    case nodeKinds.interval:
      fail("nx-ir-malformed", "NX IR image is malformed: an 'interval' node was evaluated outside a pattern list.", context, index);
    case nodeKinds.coalesce: {
      const left = evalNode(entry[1], context);
      return isEmptyValue(left) ? evalNode(entry[2], context) : left;
    }
    case nodeKinds.record:
      return evalRecord(context, index, entry);
    case nodeKinds.unionCase:
      return evalUnionCase(context, index, entry);
    case nodeKinds.element: {
      const { properties, next } = propertiesAt(context, entry, 3);
      const content = contentAt(context, index, entry, next);
      if (content.length === 1) {
        properties.content = content[0];
      } else if (content.length > 1) {
        properties.content = content;
      }
      return originated({ $type: image.string(entry[2]), ...properties }, context, index);
    }
    case nodeKinds.component:
      return evalComponentDescriptor(context, index, entry);
    case nodeKinds.actionHandler:
      return evalActionHandler(context, index, entry);
    case nodeKinds.envRead:
      return evalEnvironmentRead(context, index, entry);
    case nodeKinds.envProvide:
      return evalEnvironmentProvide(context, index, entry);
    case nodeKinds.envUpdate:
      return evalEnvironmentBundle(context, index, entry);
    case nodeKinds.envContent: {
      const engine = context.evaluation.engine;
      return engine === void 0 ? captureContent(context, index, entry[1]) : engine.content(context, index, entry[1]);
    }
    default:
      fail("nx-ir-expression", `Unknown NX IR node kind '${String(entry[0])}'.`, context, index);
  }
}
function readMember(context, nodeIndex, base, member) {
  const object = requireObject(base, "member access");
  if (Object.prototype.hasOwnProperty.call(object, member)) {
    return object[member];
  }
  if (typeof object.$type === "string" && fieldReadsAsEmpty(context.program, object.$type, member)) {
    return [];
  }
  fail("nx-ir-member", `Object does not contain member '${member}'.`, context, nodeIndex);
}
function fieldReadsAsEmpty(program, discriminator, member) {
  return program.nominalShapesFor(discriminator).some((shape) => {
    const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
    const isUpdate = declaration !== void 0 && declaration.kind.tag === "record" && declaration.kind.updateTarget !== void 0;
    return shape.fields.some((field) => field.name === member && (isUpdate || admitsEmpty(field.ty)));
  });
}
var handlerSlotsCache = /* @__PURE__ */ new WeakMap();
function handlerSlots(linked, nodeIndex) {
  let byNode = handlerSlotsCache.get(linked);
  if (byNode === void 0) {
    byNode = /* @__PURE__ */ new Map();
    handlerSlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(nodeIndex);
  if (slots === void 0) {
    slots = [...new Set(slotsRead(linked, nodeIndex).map(([slot]) => slot))].sort((left, right) => left - right);
    byNode.set(nodeIndex, slots);
  }
  return slots;
}
function capturedSlots(context, nodeIndex) {
  const slots = handlerSlots(context.linked, nodeIndex);
  const captured = new Array(slots.length === 0 ? 0 : slots[slots.length - 1] + 1);
  const rendering = context.frame === context.evaluation.renderFrame;
  for (const slot of slots) {
    if (rendering) {
      noteRenderSlot(context.evaluation, slot, true);
    }
    if (slot < context.frame.length) {
      captured[slot] = context.frame[slot];
    }
  }
  return captured;
}
function evalActionHandler(context, nodeIndex, entry) {
  const image = context.linked.module.artifact;
  const component = resolveReference(context.linked, entry[1], image.string(entry[2]));
  const action = resolveReference(context.linked, entry[4], image.string(entry[5]));
  const ownerSlot = entry[7];
  const owner = ownerSlot === NX_IR_NONE ? void 0 : resolveReference(context.linked, ownerSlot, image.string(entry[8]));
  const handler = {
    $nxKind: "actionHandler",
    linked: context.linked,
    declaration: context.declaration,
    component: `${component.linked.module.identity}::${component.declaration.name}`,
    componentName: component.declaration.name,
    emit: image.string(entry[3]),
    action,
    actionSlot: entry[6],
    owner: owner === void 0 ? void 0 : `${owner.linked.module.identity}::${owner.declaration.name}`,
    node: nodeIndex,
    body: entry[9],
    captured: capturedSlots(context, nodeIndex),
    environment: entry.length > 10 ? capturedOverrides(context.evaluation.env) : void 0,
    scope: context.evaluation.engine?.madeHandler(entry.length > 10)
  };
  madeHandlers.add(handler);
  return internal(handler);
}
function evalConstant(context, constantIndex, nodeIndex) {
  const image = context.linked.module.artifact;
  const constant = image.entry("constants", constantIndex);
  switch (constant[0]) {
    case constantKinds.int:
      return (constant[2] | 0) * 4294967296 + constant[1];
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = constant[1];
      float64Cells[littleEndian ? 1 : 0] = constant[2];
      return float64View[0];
    case constantKinds.bigint:
      fail("nx-ir-number", `The integer ${image.string(constant[1])} is outside JavaScript's safe range, which this runtime cannot hold.`, context, nodeIndex);
    default:
      fail("nx-ir-literal", `Unknown constant kind '${String(constant[0])}'.`, context, nodeIndex);
  }
}
function evalReference(context, slot, name, nodeIndex) {
  const { linked, declaration } = resolveReference(context.linked, slot, name);
  if (declaration.kind.tag === "function") {
    return internal(new FunctionReferenceValue(linked, declaration));
  }
  if (declaration.kind.tag === "value") {
    return derivedOf(context.program, context.evaluation, declaration, { kind: "value", linked, declaration }, context.depth);
  }
  fail("nx-ir-reference", `Declaration '${name}' cannot be used as a value.`, context, nodeIndex);
}
function withOriginCall(context, nodeIndex, run) {
  const sites = context.evaluation.callSites;
  if (sites === void 0)
    return run();
  sites.push({ linked: context.linked, node: nodeIndex });
  try {
    return run();
  } finally {
    sites.pop();
  }
}
function evalCall(context, nodeIndex, entry) {
  const callee = evalNode(entry[1], context);
  if (!isFunctionReference(callee)) {
    fail("nx-ir-call", "NX IR call callee did not evaluate to a function reference.", context, nodeIndex);
  }
  const count = entry[2];
  const args = [];
  for (let position = 3; position < 3 + count; position += 1) {
    const node = entry[position];
    args.push(node === NX_IR_NONE ? void 0 : evalNode(node, context));
  }
  const engine = context.evaluation.engine;
  if (engine !== void 0) {
    const outer = engine.call(context, nodeIndex, callee.linked, callee.declaration);
    try {
      return invokeFunction(context.program, callee.linked, callee.declaration, args, context.evaluation, context.depth + 1, false);
    } catch (error) {
      throw mathCallOrigin(error, context, nodeIndex);
    } finally {
      engine.leave(outer);
    }
  }
  try {
    return withOriginCall(context, nodeIndex, () => invokeFunction(context.program, callee.linked, callee.declaration, args, context.evaluation, context.depth + 1, false));
  } catch (error) {
    throw mathCallOrigin(error, context, nodeIndex);
  }
}
function evalNamedCall(context, nodeIndex, entry) {
  const callee = evalNode(entry[1], context);
  if (!isFunctionReference(callee)) {
    fail("nx-ir-call", "NX IR named call callee did not evaluate to a function value.", context, nodeIndex);
  }
  const { properties } = propertiesAt(context, entry, 2);
  const engine = context.evaluation.engine;
  if (engine !== void 0) {
    const outer = engine.call(context, nodeIndex, callee.linked, callee.declaration);
    try {
      return invokeFunctionByName(context.program, callee, properties, context.evaluation, context.depth + 1);
    } catch (error) {
      throw mathCallOrigin(error, context, nodeIndex);
    } finally {
      engine.leave(outer);
    }
  }
  try {
    return withOriginCall(context, nodeIndex, () => invokeFunctionByName(context.program, callee, properties, context.evaluation, context.depth + 1));
  } catch (error) {
    throw mathCallOrigin(error, context, nodeIndex);
  }
}
function invokeFunctionByName(program, callee, args, evaluation, depth) {
  const kind = callee.declaration.kind;
  if (kind.tag !== "function") {
    fail("nx-ir-call", `'${callee.declaration.name}' is not a function.`);
  }
  const positional = kind.params.map((param) => Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name] : void 0);
  return invokeFunction(program, callee.linked, callee.declaration, positional, evaluation, depth, false);
}
function callFunction(program, value, args = {}, options = {}) {
  const measured = (input) => {
    measureValue(input, value);
    measureRecord(input, args);
  };
  return evaluate(options, measured, (evaluation) => {
    const record = isPlainInput(value) ? asFunctionRecord(readHostValue(value, "the function callFunction is given")) : void 0;
    if (record === void 0) {
      fail("nx-ir-function-value", 'callFunction expects a Function record: { $type: "Function", module, name }.');
    }
    const linkedProgram = programOf(program);
    beginEnvironment(linkedProgram, evaluation);
    const callee = resolveFunctionRecord(linkedProgram, record, "callFunction");
    const params = callee.declaration.kind.tag === "function" ? callee.declaration.kind.params : [];
    const read = readNamedHostArguments(args, params, evaluation);
    const result = invokeFunction(linkedProgram, callee.linked, callee.declaration, read, evaluation, 0, true);
    return entryResult(declarationContext(linkedProgram, callee.linked, callee.declaration, evaluation), result);
  });
}
function entryResult(context, placed) {
  const value = placeOutput(context, placed);
  const declaration = context.declaration;
  const isOptionalResult = declaration.kind.tag === "function" && declaration.kind.isOptionalResult;
  return isOptionalResult && isEmptyValue(value) ? null : reportedOutput(value, void 0, context).value;
}
function evalRecord(context, nodeIndex, entry) {
  const image = context.linked.module.artifact;
  const name = image.string(entry[2]);
  const { linked, declaration } = resolveReference(context.linked, entry[1], name);
  if (declaration.kind.tag !== "record") {
    fail("nx-ir-record", `'${name}' is not a record.`, context, nodeIndex);
  }
  const record = declaration.kind;
  const { properties, next } = propertiesAt(context, entry, 3);
  const content = contentAt(context, nodeIndex, entry, next);
  const contentField = record.fields.find((field) => field.isContent)?.name;
  applyContentBinding(properties, contentField, record.fields, content, name, hasBodyAt(entry, next));
  const normalized = record.updateTarget !== void 0 ? normalizePatchFields({ ...context, linked, declaration, frame: [] }, record.fields, properties, name) : void 0;
  if (normalized !== void 0) {
    return originated({ $type: name, ...normalized }, context, nodeIndex);
  }
  const made = normalizeFields(context.program, linked, declaration, record.fields, properties, [], name, false, context.evaluation, name, true);
  return originated(made, context, nodeIndex);
}
function evalUnionCase(context, nodeIndex, entry) {
  const image = context.linked.module.artifact;
  const unionName = image.string(entry[2]);
  const caseName = image.string(entry[3]);
  const { linked, declaration } = resolveReference(context.linked, entry[1], unionName);
  if (declaration.kind.tag !== "union") {
    fail("nx-ir-union", `'${unionName}' is not a union.`, context, nodeIndex);
  }
  const unionCase = declaration.kind.cases.find((candidate) => candidate.name === caseName);
  if (unionCase === void 0) {
    fail("nx-ir-union", `'${unionName}' has no case '${caseName}'.`, context, nodeIndex);
  }
  if (unionCase.isConstant) {
    return caseName;
  }
  const { properties, next } = propertiesAt(context, entry, 4);
  const content = contentAt(context, nodeIndex, entry, next);
  const path = `${unionName}.${caseName}`;
  const contentField = unionCase.fields.find((field) => field.isContent)?.name;
  applyContentBinding(properties, contentField, unionCase.fields, content, path, hasBodyAt(entry, next));
  const normalized = normalizeFields(context.program, linked, declaration, unionCase.fields, properties, [], path, false, context.evaluation);
  return originated({ $type: path, ...normalized }, context, nodeIndex);
}
function evalComponentDescriptor(context, nodeIndex, entry) {
  const image = context.linked.module.artifact;
  const name = image.string(entry[2]);
  const { linked, declaration } = resolveReference(context.linked, entry[1], name);
  if (declaration.kind.tag !== "component") {
    fail("nx-ir-component", `'${name}' is not a component.`, context, nodeIndex);
  }
  const component = declaration.kind;
  const { properties, next } = propertiesAt(context, entry, 3);
  const content = contentAt(context, nodeIndex, entry, next);
  const { fields: props, handlers } = splitHandlerProperties(linked, declaration, properties, `${name} props`);
  const contentField = component.props.find((field) => field.isContent)?.name;
  applyContentBinding(props, contentField, component.props, content, name, hasBodyAt(entry, next));
  const normalized = normalizeFields(context.program, linked, declaration, component.props, props, [], `${name} props`, false, context.evaluation);
  return originated({ $type: name, ...normalized, ...handlerObject(handlers) }, context, nodeIndex);
}
var contentTypeName = "$content";
function isContent(value) {
  return isObject(value) && !isActionHandler(value) && value.$type === contentTypeName;
}
var contentSlotsCache = /* @__PURE__ */ new WeakMap();
function contentSlots(linked, body) {
  let byNode = contentSlotsCache.get(linked);
  if (byNode === void 0) {
    byNode = /* @__PURE__ */ new Map();
    contentSlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(body);
  if (slots === void 0) {
    const seen = /* @__PURE__ */ new Map();
    for (const [slot, name] of slotsRead(linked, body)) {
      if (!seen.has(slot)) {
        seen.set(slot, name);
      }
    }
    slots = [...seen.entries()].sort((left, right) => left[0] - right[0]);
    byNode.set(body, slots);
  }
  return slots;
}
var handlerOnlySlotsCache = /* @__PURE__ */ new WeakMap();
function handlerOnlySlots(linked, body) {
  let byNode = handlerOnlySlotsCache.get(linked);
  if (byNode === void 0) {
    byNode = /* @__PURE__ */ new Map();
    handlerOnlySlotsCache.set(linked, byNode);
  }
  let slots = byNode.get(body);
  if (slots === void 0) {
    const image = linked.module.artifact;
    const outside = /* @__PURE__ */ new Set();
    const inside = /* @__PURE__ */ new Set();
    const stack = [[body, false]];
    const seen = /* @__PURE__ */ new Set();
    while (stack.length > 0) {
      const [index, inHandler] = stack.pop();
      const key = `${index}:${inHandler}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      const entry = image.entry("nodes", index);
      if (entry[0] === nodeKinds.slot) {
        (inHandler ? inside : outside).add(entry[1]);
      }
      const below = inHandler || entry[0] === nodeKinds.actionHandler;
      for (const child of nodeChildren(image, index)) {
        stack.push([child, below]);
      }
    }
    slots = new Set([...inside].filter((slot) => !outside.has(slot)));
    byNode.set(body, slots);
  }
  return slots;
}
function comparedLocals(context, formula) {
  const { module: identity, declaration: declarationName, node } = formula;
  if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number") {
    return void 0;
  }
  const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : void 0);
  const declaration = linked?.module.declarationsByName.get(declarationName);
  if (linked === void 0 || declaration === void 0) {
    return void 0;
  }
  const image = linked.module.artifact;
  if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
    return void 0;
  }
  const body = image.entry("nodes", node)[1];
  const kind = declaration.kind;
  const first = kind.tag === "component" ? kind.props.length : 0;
  const end = kind.tag === "component" ? first + kind.state.length : 0;
  const handlerOnly = handlerOnlySlots(linked, body);
  const names = [];
  for (const [slot, name] of contentSlots(linked, body)) {
    if (handlerOnly.has(slot) && slot >= first && slot < end) {
      continue;
    }
    if (!names.includes(name)) {
      names.push(name);
    }
  }
  return names;
}
function formulasEqual(left, right, context, nodeIndex, known2) {
  const names = comparedLocals(known2, left);
  if (names === void 0) {
    return void 0;
  }
  if (["module", "declaration", "node", "fingerprint"].some((name) => left[name] !== right[name])) {
    return false;
  }
  const locals = (formula) => isObject(formula.locals) ? formula.locals : {};
  const [leftLocals, rightLocals] = [locals(left), locals(right)];
  for (const name of names) {
    const has = (locals2) => Object.prototype.hasOwnProperty.call(locals2, name);
    if (!has(leftLocals) && !has(rightLocals)) {
      continue;
    }
    if (has(leftLocals) !== has(rightLocals) || !valuesEqual(leftLocals[name], rightLocals[name], context, nodeIndex, known2)) {
      return false;
    }
  }
  for (const field of ["$env", "around"]) {
    const list = (formula) => Array.isArray(formula[field]) ? formula[field] : [];
    if (!valuesEqual(list(left), list(right), context, nodeIndex, known2)) {
      return false;
    }
  }
  return true;
}
function formulaOf(fragment) {
  if (fragment.deferred === void 0) {
    return void 0;
  }
  const locals = {};
  for (const [slot, name] of contentSlots(fragment.linked, fragment.node)) {
    const bound = slot < fragment.frame.length ? fragment.frame[slot] : void 0;
    if (bound !== void 0 && !Object.prototype.hasOwnProperty.call(locals, name)) {
      locals[name] = bound;
    }
  }
  const formula = {
    $type: contentTypeName,
    module: fragment.linked.module.identity,
    declaration: fragment.declaration.name,
    node: fragment.deferred,
    fingerprint: fragment.linked.module.fingerprint,
    locals
  };
  if (fragment.around.length > 0) {
    formula.around = [...fragment.around];
  }
  if (fragment.stamps.length > 0) {
    formula.$env = [...fragment.stamps];
  }
  return formula;
}
function captureContent(context, nodeIndex, body) {
  charge(context, nodeIndex, 1);
  const locals = {};
  const rendering = context.frame === context.evaluation.renderFrame;
  const handlerOnly = rendering ? handlerOnlySlots(context.linked, body) : void 0;
  for (const [slot, name] of contentSlots(context.linked, body)) {
    if (handlerOnly !== void 0) {
      noteRenderSlot(context.evaluation, slot, handlerOnly.has(slot));
    }
    const bound = slot < context.frame.length ? context.frame[slot] : void 0;
    if (bound !== void 0 && !Object.prototype.hasOwnProperty.call(locals, name)) {
      locals[name] = bound;
    }
  }
  const formula = {
    $type: contentTypeName,
    module: context.linked.module.identity,
    declaration: context.declaration.name,
    node: nodeIndex,
    fingerprint: context.linked.module.fingerprint,
    locals
  };
  const around = capturedOverrides(context.evaluation.env);
  if (around.length > 0) {
    formula.around = [...around];
  }
  return originated(formula, context, nodeIndex);
}
var refusalKey = /* @__PURE__ */ Symbol("nx.refusal");
function refusalOf(formula) {
  return formula[refusalKey];
}
function contentBuilds(program, formula) {
  const { module: identity, node } = formula;
  if (typeof identity !== "string" || typeof node !== "number") {
    return void 0;
  }
  const linked = program.modulesByIdentity.get(identity) ?? (program.entry.module.identity === identity ? program.entry : void 0);
  const image = linked?.module.artifact;
  if (linked === void 0 || image === void 0 || !Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes")) {
    return void 0;
  }
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.envContent) {
    return void 0;
  }
  const body = image.entry("nodes", entry[1]);
  if (body[0] === nodeKinds.element) {
    return image.string(body[2]);
  }
  if (body[0] === nodeKinds.component) {
    return resolveReference(linked, body[1], image.string(body[2])).declaration.name;
  }
  return void 0;
}
function runContent(context, nodeIndex, formula) {
  const { run: runContext, node, body, stamps, around } = openContent(context, nodeIndex, formula);
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers = [];
  for (const item of stamps) {
    const bundle = isObject(item) && item.bundle !== void 0;
    const entries = [];
    bundleEntriesOf(runContext, node, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: around, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  const sites = context.evaluation.callSites;
  const placeSites = sites?.splice(0, sites.length);
  const captured = context.evaluation.origins?.get(formula)?.callSites;
  if (sites !== void 0 && captured !== void 0) {
    sites.push(...captured.slice().reverse());
  }
  let result;
  try {
    result = evalNode(body, runContext);
  } finally {
    state.layers.length = depth;
    state.provided.pop();
    if (sites !== void 0) {
      sites.splice(0, sites.length, ...placeSites);
    }
  }
  return stampEnvironment(runContext, node, result, stamps, index);
}
function openContent(context, nodeIndex, formula) {
  const refuse2 = (reason) => fail("nx-ir-boundary-type", `A markup formula is not one of this program's: ${reason}.`, context, nodeIndex);
  const refusal = refusalOf(formula);
  if (refusal !== void 0) {
    fail("nx-ir-boundary-type", refusal, context, nodeIndex);
  }
  const { module: identity, declaration: declarationName, node, fingerprint } = formula;
  if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number" || typeof fingerprint !== "string") {
    return refuse2("it is not {module, declaration, node, fingerprint, locals}");
  }
  const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : void 0);
  if (linked === void 0) {
    return refuse2(`module '${identity}' is not in the program`);
  }
  if (linked.module.fingerprint !== fingerprint) {
    return refuse2(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
  }
  const declaration = linked.module.declarationsByName.get(declarationName);
  if (declaration === void 0) {
    return refuse2(`'${identity}' declares nothing named '${declarationName}'`);
  }
  const image = linked.module.artifact;
  if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
    return refuse2(`node ${node} of '${identity}' is not an envContent node`);
  }
  const body = image.entry("nodes", node)[1];
  const frame = [];
  const locals = formula.locals;
  if (isObject(locals)) {
    for (const [slot, name] of contentSlots(linked, body)) {
      if (Object.prototype.hasOwnProperty.call(locals, name)) {
        frame[slot] = locals[name];
      }
    }
  }
  const runContext = {
    program: context.program,
    linked,
    declaration,
    frame,
    evaluation: context.evaluation,
    depth: context.depth
  };
  const stamps = Array.isArray(formula[environmentField]) ? formula[environmentField] : [];
  const around = Array.isArray(formula.around) ? formula.around : [];
  return { run: runContext, node, body, stamps, around };
}
function runIfContent(context, nodeIndex, value) {
  return isContent(value) ? runContent(context, nodeIndex, value) : value;
}
function placeOutput(context, value) {
  const index = environmentIndex(context.program);
  return index.hasContent ? placeWalk(context, value, false, index.componentNames) : value;
}
function settleValue(context, value) {
  const index = environmentIndex(context.program);
  return index.hasContent ? placeWalk(context, value, true, index.componentNames) : value;
}
function settleState(context, component, state, frame) {
  if (!environmentIndex(context.program).hasContent) {
    return state;
  }
  let settled;
  component.state.forEach((field, index) => {
    if (!Object.prototype.hasOwnProperty.call(state, field.name)) {
      return;
    }
    const value = state[field.name];
    const placed = settleValue(context, value);
    if (placed !== value) {
      settled ??= { ...state };
      settled[field.name] = placed;
      frame[component.props.length + index] = placed;
    }
  });
  return settled ?? state;
}
function placeWalk(context, value, settle, componentNames) {
  if (Array.isArray(value)) {
    let changed2;
    value.forEach((item, index) => {
      const placed = placeWalk(context, item, settle, componentNames);
      if (placed !== item && changed2 === void 0) {
        changed2 = value.slice(0, index);
      }
      changed2?.push(placed);
    });
    return changed2 ?? value;
  }
  if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
    return value;
  }
  const type = value.$type;
  if (type === contentTypeName) {
    return placeWalk(context, runContent(context, void 0, value), settle, componentNames);
  }
  if (!settle && typeof type === "string" && componentNames.has(type)) {
    return value;
  }
  let changed;
  for (const [key, field] of Object.entries(value)) {
    const placed = key === environmentField ? field : placeWalk(context, field, settle, componentNames);
    if (placed !== field && changed === void 0) {
      changed = {};
      for (const [before, kept] of Object.entries(value)) {
        if (before === key) {
          break;
        }
        changed[before] = kept;
      }
    }
    if (changed !== void 0) {
      changed[key] = placed;
    }
  }
  return changed === void 0 ? value : carryOrigin(changed, value, context.evaluation);
}
function evalIntrinsic(context, nodeIndex, entry) {
  const intrinsic = intrinsicNames[entry[1]] ?? String(entry[1]);
  const { values: evaluated, next } = nodesAt(context, entry, 2);
  const args = context.evaluation.engine === void 0 ? evaluated : evaluated.map((value) => forceHeld(context, value, false));
  const expectArity = (arity) => {
    if (args.length !== arity) {
      fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects ${arity} arguments, got ${args.length}.`, context, nodeIndex);
    }
  };
  switch (intrinsic) {
    case "apply":
      expectArity(2);
      return originated(applyRecordUpdate(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic)), context, nodeIndex);
    case "merge":
      expectArity(2);
      return originated(mergeUpdateRecords(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic)), context, nodeIndex);
    case "diff":
      expectArity(2);
      return originated(diffRecordValues(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic), context, nodeIndex), context, nodeIndex);
    case "changed": {
      expectArity(1);
      const update = intrinsicRecord(args[0], intrinsic);
      const image = context.linked.module.artifact;
      const order = Array.from(entry.subarray(next + 1, next + 1 + entry[next]), (name) => image.string(name));
      return changedFieldsInOrder(update, order.length > 0 ? order : declaredFieldOrder(update, context.program));
    }
    default:
      fail("nx-ir-intrinsic", `Unknown intrinsic '${intrinsic}'.`, context, nodeIndex);
  }
}
function intrinsicRecord(value, intrinsic) {
  if (!isObject(value) || typeof value.$type !== "string") {
    fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects a record value, got ${JSON.stringify(value)}.`);
  }
  return value;
}
function applyUpdate(record, update) {
  return canonicalizeRendered(applyRecordUpdate(decodeHostRecord(record), decodeHostRecord(update))).value;
}
function mergeUpdates(first, second) {
  return canonicalizeRendered(mergeUpdateRecords(decodeHostRecord(first), decodeHostRecord(second))).value;
}
function diffRecords(before, after) {
  return canonicalizeRendered(diffRecordValues(decodeHostRecord(before), decodeHostRecord(after))).value;
}
function changedFields(update, program) {
  return changedFieldsInOrder(update, declaredFieldOrder(update, program));
}
function declaredFieldOrder(update, program) {
  const shapes = program.nominalShapesFor(update.$type);
  if (shapes.length !== 1) {
    fail("nx-ir-intrinsic", `Cannot order the fields of '${update.$type}': the program does not declare it.`);
  }
  return shapes[0].fields.map((field) => field.name);
}
function changedFieldsInOrder(update, order) {
  const keys = Object.keys(update).filter((key) => key !== "$type");
  const position = (key) => {
    const index = order.indexOf(key);
    return index < 0 ? order.length : index;
  };
  return keys.sort((left, right) => position(left) - position(right));
}
function applyRecordUpdate(record, update) {
  const expected = `${record.$type}.Update`;
  if (update.$type !== expected) {
    fail("nx-ir-intrinsic", `Cannot apply '${update.$type}' to a '${record.$type}': only '${expected}' patches it.`);
  }
  const output = { ...record };
  for (const [key, value] of Object.entries(update)) {
    if (key === "$type") {
      continue;
    }
    if (isEmptyValue(value)) {
      delete output[key];
    } else {
      output[key] = value;
    }
  }
  return output;
}
function mergeUpdateRecords(first, second) {
  if (first.$type !== second.$type) {
    fail("nx-ir-intrinsic", `Cannot merge '${first.$type}' with '${second.$type}': the updates target different records.`);
  }
  const { $type: _second, ...later } = second;
  return { ...first, ...later };
}
function diffRecordValues(before, after, context, nodeIndex) {
  if (before.$type !== after.$type) {
    fail("nx-ir-intrinsic", `Cannot diff '${before.$type}' against '${after.$type}': the records have different types.`);
  }
  const output = { $type: `${before.$type}.Update` };
  for (const key of /* @__PURE__ */ new Set([...Object.keys(before), ...Object.keys(after)])) {
    if (key === "$type") {
      continue;
    }
    const next = fieldOrEmpty(after, key);
    if (!valuesEqual(fieldOrEmpty(before, key), next, budgeted(context), nodeIndex, context)) {
      output[key] = next;
    }
  }
  return output;
}
function fieldOrEmpty(record, key) {
  return Object.prototype.hasOwnProperty.call(record, key) ? record[key] : [];
}
function valuesEqual(left, right, context, nodeIndex, known2 = context) {
  if (context !== void 0) {
    charge(context, nodeIndex, 1);
  }
  if (Array.isArray(left) && Array.isArray(right)) {
    let equal = left.length === right.length;
    if (equal) {
      for (let index = 0; index < left.length; index += 1) {
        if (!valuesEqual(left[index], right[index], context, nodeIndex, known2)) {
          equal = false;
          break;
        }
      }
    }
    return equal;
  }
  if (Array.isArray(left)) {
    return left.length === 1 && valuesEqual(left[0], right, context, nodeIndex, known2);
  }
  if (Array.isArray(right)) {
    return right.length === 1 && valuesEqual(left, right[0], context, nodeIndex, known2);
  }
  if (isFunctionReference(left) || isFunctionReference(right)) {
    return isFunctionReference(left) && isFunctionReference(right) && left.declaration === right.declaration;
  }
  if (isActionHandler(left) || isActionHandler(right)) {
    return isActionHandler(left) && isActionHandler(right) && handlersEqual(left, right, context, nodeIndex);
  }
  if (left instanceof NxFragment || right instanceof NxFragment) {
    const formula = (value) => value instanceof NxFragment ? formulaOf(value) : isObject(value) ? value : void 0;
    const [leftFormula, rightFormula] = [formula(left), formula(right)];
    if (leftFormula === void 0 || rightFormula === void 0) {
      return false;
    }
    return valuesEqual(leftFormula, rightFormula, context, nodeIndex, known2);
  }
  if (isObject(left) || isObject(right)) {
    if (!isObject(left) || !isObject(right)) {
      return false;
    }
    if (known2 !== void 0 && isContent(left) && isContent(right)) {
      const equal = formulasEqual(left, right, context, nodeIndex, known2);
      if (equal !== void 0) {
        return equal;
      }
    }
    return recordsEqual(left, right, context, nodeIndex, known2);
  }
  if (context !== void 0 && typeof left === "string" && typeof right === "string") {
    charge(context, nodeIndex, lengthCost(left.length < right.length ? left : right));
  }
  return left === right;
}
function recordsEqual(left, right, context, nodeIndex, known2 = context) {
  const [leftType, rightType] = [left.$type, right.$type];
  if (context !== void 0 && typeof leftType === "string" && typeof rightType === "string") {
    charge(context, nodeIndex, lengthCost(leftType.length < rightType.length ? leftType : rightType));
  }
  if (leftType !== rightType) {
    return false;
  }
  const isField = (key) => key !== "$type";
  const leftKeys = Object.keys(left).filter(isField);
  const rightKeys = Object.keys(right).filter(isField);
  let equal = leftKeys.length === rightKeys.length;
  if (context === void 0) {
    return equal && leftKeys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && valuesEqual(left[key], right[key], void 0, void 0, known2));
  }
  for (const key of leftKeys) {
    charge(context, nodeIndex, lengthCost(key));
  }
  for (const key of rightKeys) {
    charge(context, nodeIndex, lengthCost(key));
  }
  let held = 0;
  for (const key of leftKeys) {
    if (Object.prototype.hasOwnProperty.call(right, key)) {
      held += 1;
      if (!valuesEqual(left[key], right[key], context, nodeIndex, known2)) {
        equal = false;
      }
    } else {
      charge(context, nodeIndex, 1);
      equal = false;
    }
  }
  charge(context, nodeIndex, rightKeys.length - held);
  return equal && held === rightKeys.length;
}
function handlersEqual(left, right, context, nodeIndex) {
  let equal = left.linked === right.linked && left.declaration === right.declaration && left.body === right.body && left.captured.length === right.captured.length;
  if (equal) {
    for (let slot = 0; slot < left.captured.length; slot += 1) {
      const [mine, theirs] = [left.captured[slot], right.captured[slot]];
      const same = mine === void 0 || theirs === void 0 ? mine === theirs : valuesEqual(mine, theirs, context, nodeIndex);
      if (!same) {
        equal = false;
        break;
      }
    }
  }
  if (equal) {
    const [mine, theirs] = [left.environment, right.environment];
    equal = mine === void 0 || theirs === void 0 ? mine === theirs : valuesEqual(mine, theirs, context, nodeIndex);
  }
  return equal;
}
function sameHandler(left, right) {
  return left === right || handlersEqual(left, right);
}
function applyContentBinding(input, contentField, fields, content, path, hasBody) {
  if (content.length === 0 && !hasBody) {
    return;
  }
  if (contentField === void 0) {
    fail("nx-ir-boundary-field", `${path} does not accept content.`);
  }
  if (Object.prototype.hasOwnProperty.call(input, contentField)) {
    fail("nx-ir-boundary-field", `${path} field '${contentField}' was supplied both as a property and as content.`);
  }
  const declared = fields.find((field) => field.name === contentField)?.ty;
  const bindsList = declared !== void 0 && admitsMany(declared);
  input[contentField] = bindsList || content.length !== 1 ? [...content] : content[0];
}
function normalizeFields(program, linked, declaration, fields, input, frame, path, requireExplicit, evaluation, typed, untyped = false) {
  const isTyped = typed !== void 0 && !untyped;
  let known2 = fieldNames.get(fields);
  if (known2 === void 0) {
    known2 = new Set(fields.map((field) => field.name));
    fieldNames.set(fields, known2);
  }
  for (const key in input) {
    if (!known2.has(key) && !(isTyped && key === "$type") && Object.prototype.hasOwnProperty.call(input, key)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
    }
  }
  const context = { program, linked, declaration, frame, evaluation, depth: 0 };
  const firstSlot = frame.length;
  const output = typed !== void 0 ? { $type: typed } : {};
  let settles = typed === declaration.name && declaration.kind.tag === "record" && declaration.kind.fields === fields && declaration.kind.updateTarget === void 0 && !declaration.kind.isAbstract;
  for (let offset = 0; offset < fields.length; offset += 1) {
    const field = fields[offset];
    let value;
    if (Object.prototype.hasOwnProperty.call(input, field.name) && !(isTyped && field.name === "$type")) {
      value = normalizeValue(context, field.ty, input[field.name], `${path}.${field.name}`);
    } else if (!requireExplicit && field.default >= 0) {
      try {
        value = normalizeValue(context, field.ty, evalNode(field.default, context), `${path}.${field.name}`);
      } catch (error) {
        evaluation.defaultFailed = true;
        throw error;
      }
    } else if (!field.isRequired && admitsEmpty(field.ty)) {
      value = [];
    } else {
      fail("nx-ir-boundary-field", `Missing required ${path} field '${field.name}'.`, context);
    }
    if (!(admitsEmpty(field.ty) && isEmptyValue(value))) {
      output[field.name] = value;
      settles &&= isSettled(value);
    } else {
      settles &&= field.default < 0;
    }
    frame[firstSlot + offset] = value;
  }
  if (settles) {
    settledAs.set(output, declaration);
  }
  return output;
}
var settledAs = /* @__PURE__ */ new WeakMap();
function isSettled(value) {
  return typeof value !== "object" || value !== null && (Array.isArray(value) && value.length === 0 || settledAs.has(value));
}
function listKey(context, ty) {
  if (ty.kind === "primitive") {
    return ty.name === "object" ? void 0 : ty.name;
  }
  if (ty.kind !== "nominal") {
    return void 0;
  }
  const declaration = resolveReference(context.linked, ty.slot, ty.name).declaration;
  return declaration.kind.tag === "record" && declaration.kind.updateTarget === void 0 ? declaration : void 0;
}
var fieldNames = /* @__PURE__ */ new WeakMap();
function normalizePatchFields(context, fields, input, path) {
  const byName = new Map(fields.map((field) => [field.name, field]));
  for (const key of Object.keys(input)) {
    if (!byName.has(key)) {
      fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
    }
  }
  const output = {};
  for (const field of fields) {
    if (!Object.prototype.hasOwnProperty.call(input, field.name)) {
      continue;
    }
    const value = input[field.name];
    if ((value === null || isEmptyValue(value)) && !admitsEmpty(field.ty)) {
      fail("nx-ir-boundary-type", `Expected ${path}.${field.name} to hold a value; an update record clears a field only where the target declares it optional.`);
    }
    output[field.name] = normalizeValue(context, field.ty, value, `${path}.${field.name}`);
  }
  return output;
}
function normalizeValue(context, ty, value, path) {
  if (ty.kind === "seq") {
    const items = value === null ? [] : Array.isArray(value) ? value : [value];
    if (items.length === 0) {
      if (ty.mayBeEmpty) {
        return [];
      }
      fail("nx-ir-boundary-type", `Expected ${path} to hold at least one value, got the empty value.`);
    }
    if (!ty.mayBeMany && items.length > 1) {
      fail("nx-ir-boundary-type", `Expected ${path} to hold at most one value, got a sequence of ${items.length}.`);
    }
    const unbudgeted = context.evaluation.remaining === Infinity;
    let key;
    if (ty.mayBeMany && unbudgeted && items === value) {
      key = listKey(context, ty.item);
      if (key !== void 0 && settledAs.get(items) === key) {
        return items;
      }
    }
    const normalized = new Array(items.length);
    let settles = key !== void 0;
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index];
      const fitted = settles && typeof item === "object" && item !== null && settledAs.get(item) === key ? item : normalizeValue(context, ty.item, item, `${path}[${index}]`);
      normalized[index] = fitted;
      settles &&= isSettled(fitted);
    }
    if (settles) {
      settledAs.set(normalized, key);
    }
    return ty.mayBeMany ? normalized : normalized[0];
  }
  if (Array.isArray(value) && !isObjectType(ty)) {
    if (value.length === 1) {
      return normalizeValue(context, ty, value[0], path);
    }
    fail("nx-ir-boundary-type", value.length === 0 ? `Expected ${path} to hold a value, got the empty value.` : `Expected ${path} to hold one value, got a sequence of ${value.length}.`);
  }
  charge(context, void 0, 1);
  if (value === null) {
    fail("nx-ir-boundary-type", `Expected ${path} to hold a value, got null.`);
  }
  if (value instanceof NxFragment) {
    if (fragmentFits(context, ty, value, path)) {
      return value;
    }
    value = force(context, value);
  }
  switch (ty.kind) {
    case "primitive":
      return normalizePrimitiveValue(ty.name, value, path);
    // The value is read at the base first, so a `float32` is compared once rounded.
    case "constrained": {
      const normalized = normalizePrimitiveValue(ty.base, value, path);
      if (typeof normalized !== "number" || !intervalAdmits(ty.interval, normalized)) {
        fail("nx-ir-boundary-constraint", `Expected ${path} to be in ${intervalText(ty.interval)}, got ${typeof normalized === "number" ? intervalNumberText(ty.interval, normalized) : String(normalized)}.`);
      }
      return normalized;
    }
    case "nominal":
      return normalizeNominalValue(context, ty, value, path);
    case "function":
    case "anyFunction": {
      if (isFunctionReference(value)) {
        return value;
      }
      const record = asFunctionRecord(value);
      if (record === void 0) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a function value.`);
      }
      return internal(resolveFunctionRecord(context.program, record, path));
    }
    default:
      fail("nx-ir-schema", `Unknown type kind '${String(ty.kind)}'.`);
  }
}
function fragmentFits(context, ty, fragment, path) {
  if (ty.kind === "primitive") {
    return ty.name === "object";
  }
  if (ty.kind !== "nominal") {
    return false;
  }
  let resolved;
  try {
    resolved = resolveReference(context.linked, ty.slot, ty.name);
  } catch {
    return false;
  }
  const { linked, declaration } = resolved;
  const kind = declaration.kind;
  const constructed = fragment.typeName;
  if (kind.tag === "record") {
    if (kind.updateTarget !== void 0) {
      return false;
    }
    if (constructed === declaration.name) {
      return !kind.isAbstract;
    }
    try {
      resolveSubtype(context.program, constructed, `${linked.module.identity}::${declaration.name}`, declaration.name, path);
      return true;
    } catch {
      return false;
    }
  }
  if (kind.tag === "union") {
    return constructed.startsWith(`${declaration.name}.`) && kind.cases.some((candidate) => !candidate.isConstant && candidate.name === constructed.slice(declaration.name.length + 1));
  }
  return true;
}
function normalizePrimitiveValue(name, value, path) {
  switch (name) {
    case "int":
    case "int64":
    case "float64":
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      return value;
    // A host format such as JSON cannot spell the narrow types, so a number takes the width of its
    // site on the terms a literal written there does.
    case "int32":
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      if (!Number.isInteger(value)) {
        fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value}.`);
      }
      if (value < -2147483648 || value > 2147483647) {
        fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value} (out of range for int32).`);
      }
      return value;
    case "float32": {
      if (typeof value !== "number") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
      }
      const rounded = Math.fround(value);
      if (Number.isInteger(value) && rounded !== value) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a float32, got ${value} (not exact as a float32).`);
      }
      return rounded;
    }
    case "string":
      if (typeof value !== "string") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a string.`);
      }
      return value;
    case "boolean":
      if (typeof value !== "boolean") {
        fail("nx-ir-boundary-type", `Expected ${path} to be a boolean.`);
      }
      return value;
    case "object":
      return value;
    default:
      fail("nx-ir-schema", `Unknown primitive type '${name}'.`);
  }
}
function normalizeNominalValue(context, ty, value, path) {
  const { linked, declaration } = resolveReference(context.linked, ty.slot, ty.name);
  const display = declaration.name;
  const kind = declaration.kind;
  if (kind.tag === "record" && kind.updateTarget !== void 0) {
    const object = requireObject(value, path);
    const { $type: discriminator, ...rest } = object;
    if (discriminator !== void 0 && discriminator !== display) {
      fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${String(discriminator)}'.`);
    }
    const declaringContext = { ...context, linked, declaration, frame: [] };
    return carryOrigin({ $type: display, ...normalizePatchFields(declaringContext, kind.fields, rest, path) }, object, context.evaluation);
  }
  if (kind.tag === "record") {
    const object = requireObject(value, path);
    const discriminator = object.$type;
    if (discriminator !== void 0 && discriminator !== display) {
      const key = `${linked.module.identity}::${declaration.name}`;
      const subtype = resolveSubtype(context.program, String(discriminator), key, display, path);
      const { $type: _derived, ...derived } = object;
      return carryOrigin({
        $type: subtype.discriminator,
        ...normalizeFields(context.program, subtype.linked, subtype.linked.module.declarationsByName.get(subtype.discriminator) ?? declaration, subtype.fields, derived, [], path, false, context.evaluation)
      }, object, context.evaluation);
    }
    if (context.evaluation.remaining === Infinity && settledAs.get(object) === declaration) {
      return object;
    }
    if (kind.isAbstract) {
      fail("nx-ir-boundary-type", discriminator === void 0 ? `Expected ${path} to be a concrete type extending ${display}, got an object with no '$type' discriminator naming one.` : `Expected ${path} to be a concrete type extending ${display}, got abstract '${display}'.`);
    }
    return carryOrigin(normalizeFields(context.program, linked, declaration, kind.fields, object, [], path, false, context.evaluation, display), object, context.evaluation);
  }
  if (kind.tag === "component") {
    const object = requireObject(value, path);
    if (object.$type === contentTypeName) {
      const built = contentBuilds(context.program, object);
      return built !== void 0 && !kind.isAbstract && built !== display ? { ...object, [refusalKey]: `Expected ${path} to be a ${display}, got markup that builds a '${built}'.` } : value;
    }
    if (object.$type !== void 0 && object.$type !== display) {
      return value;
    }
    const { $type: _discard, ...properties } = object;
    const { fields, handlers } = splitHandlerProperties(linked, declaration, properties, path);
    const normalized = normalizeFields(context.program, linked, declaration, kind.props, fields, [], path, false, context.evaluation);
    return carryOrigin({ $type: display, ...normalized, ...handlerObject(handlers) }, object, context.evaluation);
  }
  if (kind.tag === "union") {
    if (typeof value === "string") {
      const constantCase = kind.cases.find((item) => item.name === value && item.isConstant);
      if (constantCase === void 0) {
        fail("nx-ir-boundary-type", `Invalid constant union case for ${path}: '${value}' is not a case of ${display}.`);
      }
      return value;
    }
    const object = requireObject(value, path);
    const typeName = object.$type;
    if (typeof typeName !== "string") {
      fail("nx-ir-boundary-type", `Expected ${path} to include a '$type' discriminator.`);
    }
    const prefix = `${display}.`;
    if (!typeName.startsWith(prefix)) {
      fail("nx-ir-boundary-type", `Expected ${path} to be a ${display} union case.`);
    }
    const caseName = typeName.slice(prefix.length);
    const unionCase = kind.cases.find((item) => item.name === caseName);
    if (unionCase === void 0) {
      fail("nx-ir-boundary-type", `Invalid union case '${typeName}' for ${path}.`);
    }
    return carryOrigin(normalizeFields(context.program, linked, declaration, unionCase.fields, object, [], path, false, context.evaluation, typeName), object, context.evaluation);
  }
  return value;
}
function resolveSubtype(program, discriminator, expected, display, path) {
  const candidates = program.nominalShapesFor(discriminator).filter((shape) => shape.bases.includes(expected));
  if (candidates.length > 1) {
    fail("nx-ir-boundary-type", `Ambiguous subtype at ${path}: ${candidates.length} declarations named '${discriminator}' extend ${display}, and a '$type' discriminator cannot tell them apart.`);
  }
  const only = candidates[0];
  if (only === void 0) {
    fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${discriminator}'.`);
  }
  if (only.isAbstract) {
    fail("nx-ir-boundary-type", `Expected ${path} to be a concrete type extending ${display}, got abstract '${discriminator}'.`);
  }
  return only;
}
function evalBinary(context, nodeIndex, operator, lhs, rhs) {
  const number = (value) => checkedNumber(context, nodeIndex, value, operator);
  switch (operator) {
    case "add":
      return number(lhs) + number(rhs);
    case "sub":
      return number(lhs) - number(rhs);
    case "mul":
      return number(lhs) * number(rhs);
    case "div": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return number(lhs) / divisor;
    }
    // A `float32` operation computed on `float64` operands and rounded to the nearest `float32` is
    // the `float32` operation itself, so its result is the value the interpreter computes.
    case "fadd32":
      return Math.fround(number(lhs) + number(rhs));
    case "fsub32":
      return Math.fround(number(lhs) - number(rhs));
    case "fmul32":
      return Math.fround(number(lhs) * number(rhs));
    case "fdiv32": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return Math.fround(number(lhs) / divisor);
    }
    case "idiv": {
      const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
      const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(Math.trunc(dividend / divisor));
    }
    case "mod": {
      const divisor = number(rhs);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(number(lhs) % divisor);
    }
    case "imod": {
      const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
      const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
      if (divisor === 0) {
        fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
      }
      return normalizeSignedZero(dividend % divisor);
    }
    case "concat":
      if (typeof lhs !== "string" || typeof rhs !== "string") {
        fail("nx-ir-operator", "Operator 'concat' requires string operands.", context, nodeIndex);
      }
      charge(context, nodeIndex, Math.floor((lhs.length + rhs.length) / TEXT_UNITS));
      return lhs + rhs;
    // Equality compares what placing would give: the formulas placing would run are run.
    case "eq":
    case "ne": {
      const [left, right] = forcing(context.evaluation, () => [
        placeOutput(context, forceHeld(context, lhs, true)),
        placeOutput(context, forceHeld(context, rhs, true))
      ]);
      return valuesEqual(left, right, budgeted(context), nodeIndex, context) === (operator === "eq");
    }
    case "lt":
      return number(lhs) < number(rhs);
    case "le":
      return number(lhs) <= number(rhs);
    case "gt":
      return number(lhs) > number(rhs);
    case "ge":
      return number(lhs) >= number(rhs);
    default:
      fail("nx-ir-operator", `Unknown binary operator '${String(operator)}'.`, context, nodeIndex);
  }
}
function primitiveText(context, nodeIndex, value, type) {
  const refuse2 = () => fail("nx-ir-operator", `A text conversion from '${type}' cannot render ${describeValue(value)}.`, context, nodeIndex);
  switch (type) {
    case "boolean":
      return typeof value === "boolean" ? String(value) : refuse2();
    case "float32":
      return typeof value === "number" ? float32Text(value) : refuse2();
    case "float64":
      return typeof value === "number" ? String(value) : refuse2();
    case "int":
    case "int32":
    case "int64":
      return typeof value === "number" ? String(value) : refuse2();
    default:
      return fail("nx-ir-operator", `A text conversion names '${type}', which has no text form.`, context, nodeIndex);
  }
}
function describeValue(value) {
  return Array.isArray(value) ? "a list" : `a ${typeof value}`;
}
function checkedNumber(context, nodeIndex, value, operation) {
  if (typeof value !== "number") {
    fail("nx-ir-number", `Operator '${operation}' requires JavaScript-safe numeric values.`, context, nodeIndex);
  }
  return value;
}
function checkedInteger(context, nodeIndex, value, operation) {
  if (!Number.isInteger(value)) {
    fail("nx-ir-number", `Operator '${operation}' requires integer operands for integer results.`, context, nodeIndex);
  }
  return value;
}
function normalizeSignedZero(value) {
  return Object.is(value, -0) ? 0 : value;
}
function requireBoolean(context, nodeIndex, value, what) {
  if (typeof value !== "boolean") {
    fail("nx-ir-type", `Expected a boolean for '${what}', got ${describeValue(value)}.`, context, nodeIndex);
  }
  return value;
}
function isEmptyValue(value) {
  return Array.isArray(value) && value.length === 0;
}
function optionalItem(value) {
  if (Array.isArray(value) && value.length <= 1) {
    return value[0];
  }
  return value;
}
function patternMatches(value, pattern, context, nodeIndex) {
  if (isEmptyValue(pattern) || isEmptyValue(value)) {
    return isEmptyValue(pattern) && isEmptyValue(value);
  }
  if (isObject(value) && isObject(pattern) && typeof pattern.$type === "string") {
    return value.$type === pattern.$type;
  }
  return valuesEqual(value, pattern, budgeted(context), nodeIndex, context);
}
function isFunctionReference(value) {
  return value instanceof FunctionReferenceValue;
}
function requireObject(value, path) {
  if (!isObject(value)) {
    fail("nx-ir-boundary-type", `Expected ${path} to be an object.`);
  }
  return value;
}
function isObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function mathCallOrigin(error, context, nodeIndex) {
  if (!(error instanceof NxIrRuntimeError) || !error.diagnostics.some((item) => item.code.startsWith("nx-math-") && item.source === void 0))
    return error;
  const source = diagnostic("", "", context, nodeIndex).source;
  if (source === void 0)
    return error;
  return new NxIrRuntimeError(error.diagnostics.map((item) => item.code.startsWith("nx-math-") && item.source === void 0 ? { ...item, source } : item));
}

// dist/src/host.js
function colorToSrgb(value) {
  const srgb = nxStandardColor(colorToGamutOperation, [value, "srgb"]);
  return [srgb.r, srgb.g, srgb.b, srgb.alpha];
}
var colorToGamutOperation = nxStandardColorNames.indexOf("toGamut");
function isPlainInput(value) {
  if (typeof value !== "object" || value === null || madeHandlers.has(value)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(value);
  return prototype === null || Object.getPrototypeOf(prototype) === null;
}
function measureValue(measure, value) {
  if (measure.size > measure.limit) {
    return;
  }
  const pending = [];
  let reserved = 0;
  let next = value;
  for (; ; ) {
    measure.size += 1;
    if (typeof next === "string") {
      measure.size += lengthCost(next);
    } else if (Array.isArray(next)) {
      pending.push({ items: next, object: void 0, keys: void 0, index: 0, reserved: 0 });
    } else if (isPlainInput(next)) {
      const keys = Object.keys(next);
      let members = 0;
      for (const key of keys) {
        if (next[key] !== void 0) {
          members += 1;
        }
      }
      const least = Math.max(members - 1, 0);
      if (least > measure.limit - measure.size - reserved) {
        measure.size += reserved + least;
        return;
      }
      reserved += least;
      pending.push({ items: void 0, object: next, keys, index: 0, reserved: least });
    }
    if (measure.size > measure.limit) {
      return;
    }
    for (; ; ) {
      const top = pending[pending.length - 1];
      if (top === void 0) {
        return;
      }
      if (top.items !== void 0) {
        if (top.index < top.items.length) {
          next = top.items[top.index++];
          break;
        }
        pending.pop();
        continue;
      }
      const keys = top.keys;
      if (top.index >= keys.length) {
        pending.pop();
        continue;
      }
      const key = keys[top.index++];
      const held = top.object[key];
      if (held === void 0) {
        continue;
      }
      if (key === "$type" && typeof held === "string") {
        measure.size += lengthCost(held);
        if (measure.size > measure.limit) {
          return;
        }
        continue;
      }
      if (top.reserved > 0) {
        top.reserved -= 1;
        reserved -= 1;
      }
      measure.size += lengthCost(key);
      if (measure.size > measure.limit) {
        return;
      }
      next = held;
      break;
    }
  }
}
function measureValues(measure, values) {
  if (!Array.isArray(values)) {
    measureValue(measure, values);
    return;
  }
  for (let index = 0; index < values.length && measure.size <= measure.limit; index += 1) {
    measureValue(measure, values[index]);
  }
}
function measureRecord(measure, fields) {
  measureValue(measure, fields === void 0 ? {} : fields);
}
function measureInputSize(value, limit) {
  if (limit !== void 0 && !(Number.isSafeInteger(limit) && limit >= 0)) {
    fail("nx-ir-options", `The limit of measureInputSize must be a non-negative safe integer, got ${String(limit)}.`);
  }
  const measure = { size: 0, limit: limit ?? Infinity };
  measureValue(measure, value);
  return measure.size;
}
function readHostValue(value, path, fresh = false) {
  if (!fresh && isReadAsPassed(value, 0)) {
    return value;
  }
  const frames = [];
  const entered = /* @__PURE__ */ new Set();
  const copyOf = (frame) => frame.copy ??= frame.keys === void 0 ? frame.source.slice() : { ...frame.source };
  const here = () => path + frames.map((frame) => frame.keys === void 0 ? `[${frame.index - 1}]` : `.${frame.keys[frame.index - 1]}`).join("");
  let next = value;
  for (; ; ) {
    if (Array.isArray(next) || isPlainInput(next)) {
      if (entered.has(next)) {
        fail("nx-ir-boundary-type", `Expected ${here()} to be a value of finite size, got an object that holds itself.`);
      }
      entered.add(next);
      frames.push({ source: next, keys: Array.isArray(next) ? void 0 : Object.keys(next), index: 0, copy: void 0 });
    } else {
      if (!isHostScalar(next)) {
        const got = describeHostValue(next);
        fail("nx-ir-boundary-type", `Expected ${here()} to be ${hostValueKinds}, got ${got}${typeof next === "object" ? ", which is not a plain object" : ""}.`);
      }
      if (frames.length === 0) {
        return next;
      }
    }
    for (; ; ) {
      const top = frames[frames.length - 1];
      if (top.keys === void 0) {
        const items = top.source;
        if (top.index < items.length) {
          next = items[top.index++];
          break;
        }
      } else {
        const object = top.source;
        let held;
        while (held === void 0 && top.index < top.keys.length) {
          const key = top.keys[top.index++];
          held = object[key];
          if (held === void 0) {
            delete copyOf(top)[key];
          }
        }
        if (held !== void 0) {
          next = held;
          break;
        }
      }
      frames.pop();
      entered.delete(top.source);
      const read = fresh ? copyOf(top) : top.copy ?? top.source;
      const parent = frames[frames.length - 1];
      if (parent === void 0) {
        return read;
      }
      if (read !== top.source) {
        const copy = copyOf(parent);
        if (parent.keys === void 0) {
          copy[parent.index - 1] = read;
        } else {
          copy[parent.keys[parent.index - 1]] = read;
        }
      }
    }
  }
}
function ownHostValue(value) {
  if (isReadAsPassed(value, 0)) {
    return copyAsPassed(value);
  }
  try {
    return readHostValue(value, "", true);
  } catch (error) {
    if (error instanceof NxIrRuntimeError) {
      return value;
    }
    throw error;
  }
}
function copyAsPassed(value) {
  if (typeof value !== "object" || value === null) {
    return value;
  }
  if (Array.isArray(value)) {
    const items = new Array(value.length);
    for (let index = 0; index < value.length; index += 1) {
      const item = value[index];
      items[index] = typeof item === "object" ? copyAsPassed(item) : item;
    }
    return items;
  }
  const prototype = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null || madeHandlers.has(value)) {
    return value;
  }
  const copy = {};
  const object = value;
  for (const key in object) {
    const held = object[key];
    const own = typeof held === "object" ? copyAsPassed(held) : held;
    if (key === "__proto__") {
      Object.defineProperty(copy, key, { value: own, writable: true, enumerable: true, configurable: true });
    } else {
      copy[key] = own;
    }
  }
  return copy;
}
var READ_AS_PASSED_DEPTH = 32;
function isReadAsPassed(value, depth) {
  if (typeof value !== "object") {
    return typeof value === "string" || typeof value === "number" || typeof value === "boolean";
  }
  if (value === null) {
    return true;
  }
  if (depth >= READ_AS_PASSED_DEPTH) {
    return false;
  }
  if (Array.isArray(value)) {
    for (let index = 0; index < value.length; index += 1) {
      const item = value[index];
      if (typeof item !== "string" && typeof item !== "number" && typeof item !== "boolean" && !isReadAsPassed(item, depth + 1)) {
        return false;
      }
    }
    return true;
  }
  const prototype = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) {
    return isFunctionReference(value);
  }
  const object = value;
  if (object.$nxKind !== void 0 && madeHandlers.has(object)) {
    return true;
  }
  for (const key in object) {
    const held = object[key];
    if (typeof held !== "string" && typeof held !== "number" && typeof held !== "boolean" && !isReadAsPassed(held, depth + 1)) {
      return false;
    }
  }
  return true;
}
var hostValueKinds = "null, a boolean, a number, a string, an array or a plain object";
function isHostScalar(value) {
  switch (typeof value) {
    case "string":
    case "number":
    case "boolean":
      return true;
    case "object":
      return value === null || madeHandlers.has(value) || isFunctionReference(value);
    default:
      return false;
  }
}
function describeHostValue(value) {
  if (typeof value !== "object" || value === null) {
    return value === void 0 ? "undefined" : typeof value === "function" ? "a function" : `a ${typeof value}`;
  }
  let name;
  try {
    name = Object.getPrototypeOf(value)?.constructor?.name;
  } catch {
    name = void 0;
  }
  return typeof name === "string" && name !== "" ? `an instance of ${name}` : "an object of a class with no name";
}
function requirePlainRecord(fields, path) {
  if (!isPlainInput(fields)) {
    const got = Array.isArray(fields) ? "an array" : fields === null ? "null" : describeHostValue(fields);
    fail("nx-ir-boundary-type", `Expected ${path} to be a plain object, got ${got}.`);
  }
}
function requireHostList(values, path) {
  if (!Array.isArray(values)) {
    const got = values === null ? "null" : isPlainInput(values) ? "a plain object" : describeHostValue(values);
    fail("nx-ir-boundary-type", `Expected ${path} to be an array, got ${got}.`);
  }
}
function readHostRecord(fields, path) {
  requirePlainRecord(fields, path);
  return readHostValue(fields, path);
}
function readHostValues(values, path, pathOf, fresh = false) {
  requireHostList(values, path);
  let read;
  for (let index = 0; index < values.length; index += 1) {
    const value = readHostValue(values[index], pathOf(index), fresh);
    if (value !== values[index]) {
      (read ??= values.slice())[index] = value;
    }
  }
  return read ?? values;
}
function decodeHostValue(value) {
  if (value === null) {
    return [];
  }
  if (Array.isArray(value)) {
    return value.map(decodeHostValue);
  }
  if (!isObject(value)) {
    return value;
  }
  const output = {};
  for (const [key, item] of Object.entries(value)) {
    output[key] = decodeHostValue(item);
  }
  return output;
}
function decodeHostRecord(value) {
  return decodeHostValue(value);
}

// dist/src/environment.js
var environmentPrefix = "env.";
var bundleTypeName = "env.Update";
var bundleEntriesField = "$entries";
var environmentField = "$env";
var NxEnvironment = class _NxEnvironment {
  /** The root values, by the names the host gave them. */
  roots;
  /** The overrides entered, outermost first. */
  entries;
  /** @internal Use {@link environment}. */
  constructor(roots, entries) {
    this.roots = Object.freeze(roots.slice());
    this.entries = Object.freeze(entries.slice());
    Object.freeze(this);
  }
  /**
   * This environment extended with the overrides a component descriptor's `$env` carries, inside
   * the ones it holds: the environment to initialize, render or dispatch the descriptor's
   * component in. A descriptor without `$env` answers this environment. A malformed `$env` is
   * refused with `nx-ir-boundary-type`. The values are checked when a call is given the result.
   */
  enter(descriptor) {
    if (!isPlainInput(descriptor)) {
      return this;
    }
    const entries = parseEnvironmentEntries(descriptor[environmentField]);
    return entries.length === 0 ? this : new _NxEnvironment(this.roots, [...this.entries, ...entries]);
  }
};
var rootEnvironment = new NxEnvironment([], []);
function environment(values = {}) {
  requirePlainRecord(values, "the root environment values");
  return new NxEnvironment(Object.entries(values).filter((entry) => entry[1] !== void 0), []);
}
function malformedEnvironment(message) {
  fail("nx-ir-boundary-type", `A component descriptor's '$env' is malformed: ${message}.`);
}
function parseEnvironmentEntries(carried) {
  if (carried === void 0 || carried === null) {
    return [];
  }
  if (!Array.isArray(carried)) {
    malformedEnvironment("it is not a list");
  }
  return carried.map(parseEnvironmentEntry);
}
function parseEnvironmentEntry(item) {
  if (!isPlainInput(item)) {
    malformedEnvironment("an entry is not a record");
  }
  const entry = item;
  if ("bundle" in entry && entry.bundle !== void 0) {
    if (!Array.isArray(entry.bundle)) {
      malformedEnvironment("a 'bundle' entry is not a list");
    }
    return { bundle: entry.bundle.map(parseEnvironmentEntry) };
  }
  const value = entry.value;
  if (typeof value !== "string") {
    malformedEnvironment("an entry has no 'value' string");
  }
  const path = entry.path;
  let fields;
  if (path === void 0 || path === null) {
    fields = [];
  } else if (typeof path === "string") {
    fields = [path];
  } else if (Array.isArray(path)) {
    fields = path.map((field) => {
      if (typeof field !== "string") {
        malformedEnvironment("a 'path' entry is not a string");
      }
      return field;
    });
  } else {
    malformedEnvironment("an entry's 'path' is not a list");
  }
  if ("formula" in entry && entry.formula !== void 0) {
    checkFormulaShape(entry.formula);
    return { value, path: fields, formula: entry.formula };
  }
  if (!("to" in entry) || entry.to === void 0) {
    malformedEnvironment("an entry has no 'to' and no 'formula'");
  }
  return { value, path: fields, to: entry.to };
}
function checkFormulaShape(formula) {
  if (!isPlainInput(formula)) {
    malformedEnvironment("a 'formula' is not a record");
  }
  const record = formula;
  for (const name of ["module", "declaration", "fingerprint"]) {
    if (typeof record[name] !== "string") {
      malformedEnvironment(`a 'formula' has no '${name}' string`);
    }
  }
  if (typeof record.node !== "number" || !Number.isInteger(record.node) || record.node < 0) {
    malformedEnvironment("a 'formula' has no 'node' index");
  }
  if (record.locals !== void 0 && record.locals !== null && !isPlainInput(record.locals)) {
    malformedEnvironment("a 'formula's 'locals' is not a record");
  }
}
function withoutEnvironment(props) {
  if (!Object.hasOwn(props, environmentField)) {
    return props;
  }
  const { [environmentField]: _env, ...rest } = props;
  return rest;
}
var environmentIndexes = /* @__PURE__ */ new WeakMap();
function environmentKey(linked, declaration) {
  return `${linked.module.identity}::${declaration.name.slice(environmentPrefix.length)}`;
}
function environmentIndex(program) {
  const known2 = environmentIndexes.get(program);
  if (known2 !== void 0) {
    return known2;
  }
  const qualified = /* @__PURE__ */ new Map();
  const simple = /* @__PURE__ */ new Map();
  const componentNames = /* @__PURE__ */ new Set();
  const formulas = /* @__PURE__ */ new Map();
  const modules = /* @__PURE__ */ new Set([program.entry, ...program.modulesByIdentity.values()]);
  for (const linked of modules) {
    formulas.set(linked, formulaNodes(linked.module.artifact));
    for (const declaration of linked.module.declarations) {
      if (declaration.kind.tag === "component" && declaration.kind.body >= 0) {
        componentNames.add(declaration.name);
      }
      if (declaration.kind.tag !== "environment" || !declaration.name.startsWith(environmentPrefix)) {
        continue;
      }
      const key = environmentKey(linked, declaration);
      const found = { key, linked, declaration, default: declaration.kind.default, ty: declaration.kind.ty };
      qualified.set(key, found);
      const name = declaration.name.slice(environmentPrefix.length);
      simple.set(name, [...simple.get(name) ?? [], found]);
    }
  }
  const providesDeclaration = program.entry.module.declarationsByName.get("$provides");
  const provides = providesDeclaration?.kind.tag === "provides" ? { linked: program.entry, declaration: providesDeclaration, list: providesDeclaration.kind.provides } : void 0;
  const hasContent = [...modules].some((linked) => linked.module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4));
  const index = { qualified, simple, componentNames, provides, formulas, hasContent };
  environmentIndexes.set(program, index);
  return index;
}
function formulaNodes(image) {
  const found = /* @__PURE__ */ new Set();
  for (let index = 0; index < image.entryCount("nodes"); index += 1) {
    const entry = image.entry("nodes", index);
    if (entry[0] !== nodeKinds.envProvide && entry[0] !== nodeKinds.envUpdate) {
      continue;
    }
    for (const override of readOverrideCells(entry, 1).overrides) {
      if (override.formula) {
        found.add(override.value);
      }
    }
  }
  return found;
}
function environmentByHostName(index, name) {
  const qualified = index.qualified.get(name);
  if (qualified !== void 0) {
    return qualified;
  }
  const candidates = index.simple.get(name) ?? [];
  if (candidates.length === 1) {
    return candidates[0];
  }
  if (candidates.length > 1) {
    const modules = candidates.map((candidate) => candidate.key).sort();
    fail("nx-ir-environment-name", `Environment value '${name}' is declared more than once in the program (${modules.join(", ")}); name it as 'identity::${name}'.`);
  }
  fail("nx-ir-environment-name", `The program declares no environment value named '${name}'.`);
}
var Track = class {
  kind;
  low = void 0;
  heldLeaves = void 0;
  heldInputs = void 0;
  heldEdges = void 0;
  heldOwn = void 0;
  constructor(kind) {
    this.kind = kind;
  }
  get leaves() {
    return this.heldLeaves ??= /* @__PURE__ */ new Set();
  }
  get inputs() {
    return this.heldInputs ??= [];
  }
  get edges() {
    return this.heldEdges ??= [];
  }
  get ownInputs() {
    return this.heldOwn ??= [];
  }
  get hasInputs() {
    return this.heldInputs !== void 0 && this.heldInputs.length > 0;
  }
};
function newTrack(kind) {
  return new Track(kind);
}
function addInput(track, input) {
  const keyed = (kind) => kind === "root" || kind === "override" || kind === "unchecked";
  const known2 = track.inputs.some((held) => {
    if (held.kind === "edge" || input.kind === "edge") {
      return held.kind === "edge" && input.kind === "edge" && held.id === input.id;
    }
    return keyed(held.kind) && keyed(input.kind) ? held.key === input.key : held.kind === input.kind;
  });
  if (!known2) {
    track.inputs.push(input);
  }
}
function addEdge(track, variant) {
  if (track.kind === "read") {
    if (!track.edges.includes(variant)) {
      track.edges.push(variant);
    }
    return;
  }
  addInput(track, { kind: "edge", id: variant });
}
function lowest(left, right) {
  return left === void 0 ? right : right === void 0 ? left : Math.min(left, right);
}
function addUse(state, use) {
  const top = state.tracks?.[state.tracks.length - 1];
  if (top === void 0 || use === void 0) {
    return;
  }
  for (const leaf of use.leaves) {
    top.leaves.add(leaf);
  }
  top.low = lowest(top.low, use.passed);
  if (use.variant !== void 0) {
    addEdge(top, use.variant);
    return;
  }
  for (const input of use.inputs ?? []) {
    addInput(top, input);
  }
}
function inputsMark(state) {
  const top = state.tracks?.[state.tracks.length - 1];
  return top === void 0 ? void 0 : [top.inputs.length, top.edges.length];
}
function takeOwnInputs(state, mark) {
  const top = state.tracks?.[state.tracks.length - 1];
  if (mark === void 0 || top === void 0) {
    return;
  }
  const [inputs, edges] = mark;
  if (inputs < top.inputs.length) {
    top.ownInputs.push(...top.inputs.splice(inputs));
  }
  if (edges < top.edges.length) {
    for (const id of top.edges.splice(edges)) {
      top.ownInputs.push({ kind: "edge", id });
    }
  }
}
function endRead(state, key, info) {
  const tracks = state.tracks;
  const track = tracks.pop();
  const parent = tracks[tracks.length - 1];
  if (parent === void 0) {
    return;
  }
  if (!info.ownWhole) {
    track.leaves.add(key);
  }
  for (const leaf of track.leaves) {
    parent.leaves.add(leaf);
  }
  const nested = track.low;
  parent.low = lowest(parent.low, lowest(nested, info.low));
  let forwardEdges = true;
  if (!info.ownWhole && !info.capped) {
    if (info.host) {
      if (nested === void 0) {
        if (info.beneath !== void 0) {
          addInput(parent, { kind: "override", key, value: info.beneath, lookup: [...track.leaves] });
        }
        for (const input of track.ownInputs) {
          addInput(parent, input);
        }
        return;
      }
      addInput(parent, { kind: "unchecked", key });
    } else {
      addInput(parent, { kind: "root", key, edges: [...track.edges] });
      forwardEdges = false;
    }
  }
  if (forwardEdges) {
    for (const edge of track.edges) {
      addEdge(parent, edge);
    }
  }
  for (const input of track.ownInputs) {
    addInput(parent, input);
  }
  for (const input of track.inputs) {
    addInput(parent, input);
  }
}
function newEnvironmentState() {
  return {
    layers: [],
    base: 0,
    roots: /* @__PURE__ */ new Map(),
    nextId: 0,
    derived: /* @__PURE__ */ new Map(),
    evaluating: [],
    provided: [],
    providedBase: 0,
    tracks: void 0
  };
}
function capturedOverrides(state) {
  const levels = state.provided;
  const top = levels[levels.length - 1];
  if (top === void 0) {
    return [];
  }
  if (top.around === void 0) {
    let start = levels.length - 1;
    while (start > 0 && !levels[start].whole && levels[start].around === void 0) {
      start -= 1;
    }
    const first = levels[start];
    const below = first.around ?? first.own;
    top.around = start === levels.length - 1 ? below : [...below, ...levels.slice(start + 1).flatMap((level) => level.own)];
  }
  return top.around;
}
function withCapturedOverrides(context, nodeIndex, captured, work) {
  if (captured === void 0 || captured.length === 0) {
    return work();
  }
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers = [];
  for (const item of captured) {
    const bundle = isObject(item) && item.bundle !== void 0;
    const entries = [];
    bundleEntriesOf(context, nodeIndex, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: captured, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  try {
    return work();
  } finally {
    state.layers.length = depth;
    state.provided.pop();
  }
}
function withRunEnvironment(context, nodeIndex, stamps, around, work) {
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers = [];
  for (const item of stamps) {
    const bundle = isObject(item) && item.bundle !== void 0;
    const entries = [];
    bundleEntriesOf(context, nodeIndex, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: around, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  try {
    return work();
  } finally {
    state.layers.length = depth;
    state.provided.pop();
  }
}
function inEnvironment(context, nodeIndex, environment2, around, work) {
  const state = context.evaluation.env;
  const base = Math.min(state.base, state.layers.length);
  const layers = state.layers.length > base ? state.layers.splice(base) : void 0;
  const provided = state.provided;
  const providedBase = state.providedBase;
  state.provided = [];
  try {
    if (environment2.length > 0) {
      const index = environmentIndex(context.program);
      const pushed = [];
      for (const item of environment2) {
        const bundle = isObject(item) && item.bundle !== void 0;
        const entries = [];
        bundleEntriesOf(context, nodeIndex, [item], index, entries);
        for (const { target, path, source } of entries) {
          pushed.push({ set: true, key: target.key, path, source, bundle });
        }
      }
      state.provided.push({ own: around, whole: true });
      for (const layer of pushed) {
        pushEnvironmentLayer(state, layer);
      }
    } else {
      state.provided.push({ own: around, whole: true });
    }
    state.base = state.layers.length;
    state.providedBase = state.provided.length;
    return work(context);
  } finally {
    state.base = base;
    state.providedBase = providedBase;
    state.layers.length = base;
    if (layers !== void 0) {
      state.layers.push(...layers);
    }
    state.provided = provided;
  }
}
function placeSets(state, key) {
  for (let position = 0; position < state.base; position += 1) {
    const layer = state.layers[position];
    if (layer.set && layer.key === key) {
      return true;
    }
  }
  return false;
}
function pushedTouches(state, keys, start) {
  const wanted = new Set(keys);
  for (let position = state.base; position < Math.min(start, state.layers.length); position += 1) {
    if (wanted.has(state.layers[position].key)) {
      return true;
    }
  }
  return false;
}
function environmentValueOf(context, key) {
  const target = environmentIndex(context.program).qualified.get(key);
  if (target === void 0) {
    fail("nx-ir-environment-name", `The program declares no environment value '${key}'.`);
  }
  return environmentValue({ ...declarationContext(context.program, target.linked, target.declaration, context.evaluation), depth: 0 }, void 0, target);
}
function pushEnvironmentLayer(state, layer) {
  state.layers.push({ ...layer, id: state.nextId });
  state.nextId += 1;
}
function environmentToken(state, key, start) {
  for (let position = Math.min(start, state.layers.length) - 1; position >= 0; position -= 1) {
    const layer = state.layers[position];
    if (layer.key === key) {
      return layer.id;
    }
  }
  return void 0;
}
function noteEnvironmentRead(state, key) {
  for (const recording of state.evaluating) {
    if (!recording.reads.has(key)) {
      recording.reads.set(key, environmentToken(state, key, recording.start));
    }
  }
}
function derivedResult(evaluation, key, source, work) {
  const state = evaluation.env;
  const start = state.layers.length;
  const kept = state.derived.get(key);
  if (kept !== void 0) {
    let holds2 = true;
    for (const [read, token] of kept.reads) {
      if (environmentToken(state, read, start) !== token) {
        holds2 = false;
        break;
      }
    }
    if (holds2) {
      for (const read of kept.reads.keys()) {
        noteEnvironmentRead(state, read);
      }
      addUse(state, kept.tracked);
      return kept.value;
    }
  }
  const engine = evaluation.engine;
  if (engine === void 0) {
    const recording = { start, reads: /* @__PURE__ */ new Map() };
    state.evaluating.push(recording);
    let value;
    try {
      value = work();
    } finally {
      state.evaluating.pop();
    }
    state.derived.set(key, { value, reads: recording.reads, tracked: void 0 });
    return value;
  }
  return derivedForEngine(evaluation, engine, key, source, start, work);
}
function derivedForEngine(evaluation, engine, key, source, start, work) {
  const state = evaluation.env;
  const taken = engine.takeKept(evaluation, key, start);
  if (taken !== void 0) {
    return taken.value;
  }
  const recording = { start, reads: /* @__PURE__ */ new Map() };
  state.evaluating.push(recording);
  const tracks = state.tracks;
  const depth = tracks.length;
  const track = newTrack("derived");
  tracks.push(track);
  const mark = engine.beginDerived();
  let value;
  try {
    value = work();
  } finally {
    state.evaluating.pop();
    tracks.length = depth;
  }
  const passed = track.low !== void 0 && track.low < start ? track.low : void 0;
  const ended = engine.endDerived(mark, evaluation, key, source, value, track, passed);
  const tracked = {
    variant: ended.variant,
    passed,
    leaves: track.leaves,
    inputs: ended.variant === void 0 ? track.inputs : void 0
  };
  addUse(state, tracked);
  if (ended.reusable && !holdsFragment(value)) {
    state.derived.set(key, { value, reads: recording.reads, tracked });
  }
  return value;
}
function enterKept(evaluation, key, start, value, variant, leaves, hold) {
  const state = evaluation.env;
  const reads = /* @__PURE__ */ new Map();
  for (const leaf of leaves) {
    reads.set(leaf, environmentToken(state, leaf, start));
    noteEnvironmentRead(state, leaf);
  }
  const use = { variant, passed: void 0, leaves, inputs: void 0 };
  addUse(state, use);
  if (hold) {
    state.derived.set(key, { value, reads, tracked: use });
  }
}
function resolvedVariant(state, key) {
  return state.derived.get(key)?.tracked?.variant;
}
function derivedOf(program, evaluation, key, source, depth) {
  return derivedResult(evaluation, key, source, () => {
    switch (source.kind) {
      case "value": {
        const { linked, declaration } = source;
        if (declaration.kind.tag !== "value") {
          fail("nx-ir-reference", "A kept value names a declaration that is not a value.");
        }
        const kind = declaration.kind;
        const declared = { ...declarationContext(program, linked, declaration, evaluation), depth };
        return derivedRun(declared, () => {
          const value = evalNode(kind.value, declared);
          return kind.ty === void 0 ? value : normalizeValue(declared, kind.ty, value, `value '${declaration.name}'`);
        });
      }
      case "default": {
        const target = source.target;
        const declared = { ...declarationContext(program, target.linked, target.declaration, evaluation), depth };
        return derivedRun(declared, () => {
          const evaluated = cappedEnvironment(evaluation, target.key, { exhausted: true }, () => evalNode(target.default, declared));
          return normalizeValue(declared, target.ty, evaluated, `environment value '${target.key}'`);
        });
      }
      case "provide": {
        const provides = environmentIndex(program).provides;
        const provide = provides?.list[source.position];
        if (provides === void 0 || provide === void 0) {
          fail("nx-ir-reference", "A kept provide names no provide of the entry module.");
        }
        const providesContext = { ...declarationContext(program, provides.linked, provides.declaration, evaluation), depth };
        return derivedRun(providesContext, () => cappedEnvironment(evaluation, source.key, { provide: source.position }, () => evalNode(provide.value, providesContext)));
      }
    }
  });
}
function beginEnvironment(program, evaluation) {
  const given = evaluation.environment;
  if (given.roots.length === 0 && given.entries.length === 0) {
    return;
  }
  const index = environmentIndex(program);
  const state = evaluation.env;
  for (const [name, value] of given.roots) {
    const target = environmentByHostName(index, name);
    state.roots.set(target.key, hostEnvironmentValue(program, evaluation, target, [], value, name));
  }
  const layers = [];
  for (const entry of given.entries) {
    hostEnvironmentLayers(program, evaluation, index, entry, false, layers);
  }
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  state.base = state.layers.length;
}
function hostEnvironmentLayers(program, evaluation, index, entry, bundle, layers) {
  if ("bundle" in entry) {
    for (const inner of entry.bundle) {
      hostEnvironmentLayers(program, evaluation, index, inner, true, layers);
    }
    return;
  }
  const target = index.qualified.get(entry.value);
  if (target === void 0) {
    fail("nx-ir-environment-name", `A '$env' entry names '${entry.value}', which the program does not declare.`);
  }
  let source;
  if ("formula" in entry) {
    source = { formula: formulaFromData(program, readHostValue(entry.formula, "an environment formula")) };
  } else if (bundle) {
    source = { value: readHostValue(entry.to, `environment value '${entry.value}'`) };
  } else {
    source = { value: hostEnvironmentValue(program, evaluation, target, entry.path, entry.to, entry.value) };
  }
  layers.push({ set: true, key: target.key, path: entry.path, source, bundle });
}
function hostEnvironmentValue(program, evaluation, target, path, value, name) {
  const { context, ty } = environmentTypeAt(program, evaluation, target, path);
  const what = `environment value '${name}'`;
  return normalizeValue(context, ty, readHostValue(value, what), what);
}
function environmentTypeAt(program, evaluation, target, path) {
  let context = declarationContext(program, target.linked, target.declaration, evaluation);
  let ty = target.ty;
  for (const field of path) {
    let item = ty;
    while (item.kind === "seq") {
      item = item.item;
    }
    if (item.kind !== "nominal") {
      fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
    }
    const { linked, declaration } = resolveReference(context.linked, item.slot, item.name);
    if (declaration.kind.tag !== "record") {
      fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
    }
    const found = declaration.kind.fields.find((candidate) => candidate.name === field);
    if (found === void 0) {
      fail("nx-ir-environment", `Record '${declaration.name}' has no field '${field}' for an environment override.`);
    }
    context = declarationContext(program, linked, declaration, evaluation);
    ty = found.ty;
  }
  return { context, ty };
}
function environmentTarget(context, nodeIndex, slot, name) {
  const { linked, declaration } = resolveReference(context.linked, slot, name);
  const target = declaration.kind.tag === "environment" ? environmentIndex(context.program).qualified.get(environmentKey(linked, declaration)) : void 0;
  if (target === void 0) {
    fail("nx-ir-reference", `'${name}' is not an environment value.`, context, nodeIndex);
  }
  return target;
}
function evalEnvironmentRead(context, nodeIndex, entry) {
  const image = context.linked.module.artifact;
  return environmentValue(context, nodeIndex, environmentTarget(context, nodeIndex, entry[1], image.string(entry[2])));
}
function environmentValue(context, nodeIndex, target) {
  const tracks = context.evaluation.env.tracks;
  if (tracks === void 0) {
    return readEnvironment(context, nodeIndex, target, void 0);
  }
  const depth = tracks.length;
  tracks.push(newTrack("read"));
  const info = { ownWhole: false, low: void 0, host: false, capped: false, beneath: void 0 };
  let value;
  try {
    value = readEnvironment(context, nodeIndex, target, info);
  } catch (error) {
    tracks.length = depth;
    throw error;
  }
  tracks.length = depth + 1;
  endRead(context.evaluation.env, target.key, info);
  return value;
}
function readEnvironment(context, nodeIndex, target, info) {
  const state = context.evaluation.env;
  noteEnvironmentRead(state, target.key);
  const own = [];
  const beneath = [];
  let found;
  let providesBelow;
  let position = state.layers.length;
  while (position > 0) {
    position -= 1;
    const layer = state.layers[position];
    if (layer.key !== target.key) {
      continue;
    }
    if (!layer.set) {
      const below = layer.below;
      if (info !== void 0) {
        info.low = lowest(info.low, position);
        if (!("layer" in below && below.layer >= state.base)) {
          info.capped = true;
        }
      }
      if ("layer" in below) {
        position = below.layer;
        continue;
      }
      if ("provide" in below) {
        providesBelow = below.provide;
        break;
      }
      environmentCycle(context, nodeIndex, target);
    }
    const isOwn = position >= state.base;
    if (info !== void 0) {
      if (isOwn) {
        info.low = lowest(info.low, position);
      } else {
        info.host = true;
      }
    }
    const mark = isOwn && info !== void 0 ? inputsMark(state) : void 0;
    const value2 = environmentSourceValue(context, nodeIndex, target, { layer: position }, layer.source, layer);
    takeOwnInputs(state, mark);
    const patch = layer.bundle && isUpdateRecordValue(value2);
    if (layer.path.length === 0 && !patch) {
      if (isOwn) {
        if (info !== void 0) {
          info.ownWhole = true;
        }
        return applyPendingOverrides(context, nodeIndex, value2, own);
      }
      found = value2;
      break;
    }
    (isOwn ? own : beneath).push({ path: layer.path, value: value2, patch });
  }
  if (found === void 0 && providesBelow === void 0) {
    found = state.roots.get(target.key);
  }
  const base = found !== void 0 ? found : providedOrDefault(context, nodeIndex, target, providesBelow ?? Infinity);
  const value = applyPendingOverrides(context, nodeIndex, base, beneath);
  if (info !== void 0 && !info.capped) {
    info.beneath = value;
  }
  return applyPendingOverrides(context, nodeIndex, value, own);
}
function isUpdateRecordValue(value) {
  return isObject(value) && typeof value.$type === "string" && value.$type.endsWith(".Update");
}
function shortEnvironmentName(key) {
  const at = key.lastIndexOf("::");
  return at < 0 ? key : key.slice(at + 2);
}
function environmentCycle(context, nodeIndex, target) {
  const layers = context.evaluation.env.layers;
  let start = 0;
  for (let position = layers.length - 1; position >= 0; position -= 1) {
    const layer = layers[position];
    if (!layer.set && layer.key === target.key && "exhausted" in layer.below) {
      start = position;
      break;
    }
  }
  const path = [target.key];
  for (const layer of layers.slice(start)) {
    if (!layer.set && path[path.length - 1] !== layer.key) {
      path.push(layer.key);
    }
  }
  path.push(target.key);
  const named = path.map((key) => `'${shortEnvironmentName(key)}'`).join(" → ");
  fail("nx-ir-environment-cycle", `Environment value '${shortEnvironmentName(target.key)}' is read while its own default is being evaluated: ${named}.`, context, nodeIndex);
}
function environmentSourceValue(context, nodeIndex, target, below, source, layer) {
  if ("value" in source) {
    return source.value;
  }
  const evaluate2 = () => cappedEnvironment(context.evaluation, target.key, below, () => evalEnvironmentFormula(context, nodeIndex, source.formula));
  return layer === void 0 ? evaluate2() : derivedResult(context.evaluation, layer, void 0, evaluate2);
}
function evalEnvironmentFormula(context, nodeIndex, formula) {
  if (formula.refused !== void 0 || formula.linked === void 0 || formula.declaration === void 0) {
    fail("nx-ir-boundary-type", `A formula an environment override carries is not one of this program's: ${formula.refused ?? "it is malformed"}.`, context, nodeIndex);
  }
  const frame = [];
  if (formula.locals.length > 0) {
    for (const [slot, name] of slotsRead(formula.linked, formula.node)) {
      const local = formula.locals.find(([known2]) => known2 === name);
      if (local !== void 0) {
        frame[slot] = local[1];
      }
    }
  }
  const formulaContext = {
    program: context.program,
    linked: formula.linked,
    declaration: formula.declaration,
    frame,
    evaluation: context.evaluation,
    depth: context.depth
  };
  return evalNode(formula.node, formulaContext);
}
function nodeChildren(image, index) {
  const entry = image.entry("nodes", index);
  const layout = layouts.nodes[entry[0]];
  const children = [];
  if (layout === void 0) {
    return children;
  }
  const cursor = new Cursor(entry);
  cursor.position = 1;
  const walk = (ops) => {
    for (const op of ops) {
      if (typeof op === "object") {
        if ("trailing" in op) {
          if (!cursor.finished) {
            walk(op.trailing);
          }
          continue;
        }
        const cell3 = cursor.next();
        if ("flaggedList" in op) {
          const flagged = (cell3 & NX_IR_FLAGGED) !== 0;
          for (let element = 0; element < (cell3 & ~NX_IR_FLAGGED); element += 1) {
            walk(op.flaggedList);
            if (flagged) {
              cursor.next();
            }
          }
        } else {
          for (let element = 0; element < cell3; element += 1) {
            walk(op.list);
          }
        }
        continue;
      }
      const cell2 = cursor.next();
      if (op === "node" || op === "optNode" && cell2 !== NX_IR_NONE) {
        children.push(cell2);
      } else if (op === "ref" || op === "optRef" || op === "i64" || op === "f64") {
        cursor.next();
      }
    }
  };
  walk(layout);
  return children;
}
function slotsRead(linked, root) {
  const image = linked.module.artifact;
  const read = [];
  const stack = [root];
  const seen = /* @__PURE__ */ new Set();
  while (stack.length > 0) {
    const index = stack.pop();
    if (seen.has(index)) {
      continue;
    }
    seen.add(index);
    const entry = image.entry("nodes", index);
    if (entry[0] === nodeKinds.slot) {
      read.push([entry[1], image.string(entry[2])]);
    }
    stack.push(...nodeChildren(image, index));
  }
  return read;
}
function captureEnvironmentFormula(context, nodeIndex, value) {
  charge(context, nodeIndex, 1);
  const locals = [];
  const rendering = context.frame === context.evaluation.renderFrame;
  for (const [slot, name] of slotsRead(context.linked, value)) {
    if (rendering) {
      context.evaluation.renderRead[slot] = true;
    }
    const bound = slot < context.frame.length ? context.frame[slot] : void 0;
    if (bound !== void 0 && locals.every(([known2]) => known2 !== name)) {
      locals.push([name, bound]);
    }
  }
  locals.sort((left, right) => left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0);
  const data = {
    module: context.linked.module.identity,
    declaration: context.declaration.name,
    node: value,
    fingerprint: context.linked.module.fingerprint,
    locals: Object.fromEntries(locals)
  };
  return { linked: context.linked, declaration: context.declaration, node: value, locals, refused: void 0, data };
}
function formulaFromData(program, data) {
  const record = isObject(data) ? data : void 0;
  const identity = record?.module;
  const declarationName = record?.declaration;
  const node = record?.node;
  const fingerprint = record?.fingerprint;
  const localsValue = record?.locals;
  if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number" || typeof fingerprint !== "string" || !(localsValue === void 0 || isObject(localsValue) || Array.isArray(localsValue) && localsValue.length === 0)) {
    fail("nx-ir-boundary-type", "An environment formula is malformed: it is not {module, declaration, node, fingerprint, locals}.");
  }
  const locals = isObject(localsValue) ? Object.entries(localsValue) : [];
  const refused = (reason) => ({
    linked: void 0,
    declaration: void 0,
    node,
    locals,
    refused: reason,
    data
  });
  const linked = program.modulesByIdentity.get(identity);
  if (linked === void 0) {
    return refused(`module '${identity}' is not in the program`);
  }
  if (linked.module.fingerprint !== fingerprint) {
    return refused(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
  }
  const declaration = linked.module.declarationsByName.get(declarationName);
  if (declaration === void 0) {
    return refused(`'${identity}' declares nothing named '${declarationName}'`);
  }
  if (!environmentIndex(program).formulas.get(linked)?.has(node)) {
    return refused(`node ${node} of '${identity}' is not the value of a formula override`);
  }
  return { linked, declaration, node, locals, refused: void 0, data };
}
function applyPendingOverrides(context, nodeIndex, base, pending) {
  let value = base;
  for (let index = pending.length - 1; index >= 0; index -= 1) {
    const entry = pending[index];
    value = setEnvironmentPath(context, nodeIndex, value, entry.path, 0, entry.value, entry.patch);
  }
  return value;
}
function setEnvironmentPath(context, nodeIndex, value, path, at, to, patch) {
  if (at === path.length) {
    if (!patch) {
      return to;
    }
    if (isObject(value) && isObject(to) && typeof value.$type === "string") {
      return carryOrigin(applyRecordUpdate(value, to), value, context.evaluation);
    }
    fail("nx-ir-environment", "An environment update record applies only to a record value.", context, nodeIndex);
  }
  const field = path[at];
  if (!isObject(value)) {
    fail("nx-ir-environment", `Environment override of field '${field}' needs a record value.`, context, nodeIndex);
  }
  const current = Object.hasOwn(value, field) ? value[field] : void 0;
  let next;
  if (current !== void 0) {
    next = setEnvironmentPath(context, nodeIndex, current, path, at + 1, to, patch);
  } else if (at + 1 === path.length && !patch) {
    next = to;
  } else {
    fail("nx-ir-environment", `Environment override of field '${field}' found the field empty.`, context, nodeIndex);
  }
  return carryOrigin({ ...value, [field]: next }, value, context.evaluation);
}
function providedOrDefault(context, nodeIndex, target, below) {
  const evaluation = context.evaluation;
  const index = environmentIndex(context.program);
  const pending = [];
  const provides = index.provides;
  if (provides !== void 0) {
    const providesContext = {
      ...declarationContext(context.program, provides.linked, provides.declaration, evaluation),
      depth: context.depth
    };
    for (let position = Math.min(below, provides.list.length) - 1; position >= 0; position -= 1) {
      const provide = provides.list[position];
      if (provide.target !== void 0) {
        const { linked, declaration } = resolveReference(provides.linked, provide.target.slot, provide.target.name);
        if (declaration.kind.tag !== "environment" || environmentKey(linked, declaration) !== target.key) {
          continue;
        }
        const value2 = derivedOf(context.program, evaluation, `p${position}`, { kind: "provide", position, key: target.key }, context.depth);
        if (provide.path.length === 0) {
          return applyPendingOverrides(context, nodeIndex, value2, pending);
        }
        pending.push({ path: provide.path, value: value2, patch: false });
      } else {
        const bundle = derivedOf(context.program, evaluation, `b${position}:${target.key}`, { kind: "provide", position, key: target.key }, context.depth);
        const entries = bundleEntries(providesContext, provide.value, bundle, index);
        for (let entry = entries.length - 1; entry >= 0; entry -= 1) {
          const { target: set, path, source } = entries[entry];
          if (set.key !== target.key) {
            continue;
          }
          const value2 = environmentSourceValue(context, nodeIndex, target, { provide: position }, source);
          const patch = isUpdateRecordValue(value2);
          if (path.length === 0 && !patch) {
            return applyPendingOverrides(context, nodeIndex, value2, pending);
          }
          pending.push({ path, value: value2, patch });
        }
      }
    }
  }
  const value = derivedOf(context.program, evaluation, target, { kind: "default", target }, context.depth);
  return applyPendingOverrides(context, nodeIndex, value, pending);
}
function derivedRun(declared, work) {
  const engine = declared.evaluation.engine;
  return engine === void 0 ? work() : engine.derived(declared, declared.linked, declared.declaration, work);
}
function cappedEnvironment(evaluation, key, below, work) {
  const layers = evaluation.env.layers;
  const depth = layers.length;
  pushEnvironmentLayer(evaluation.env, { set: false, key, below });
  try {
    return work();
  } finally {
    layers.length = depth;
  }
}
function bundleItems(context, nodeIndex, bundle) {
  const entries = isObject(bundle) && bundle.$type === bundleTypeName ? bundle[bundleEntriesField] : void 0;
  if (!Array.isArray(entries)) {
    fail("nx-ir-environment", `A bundle needs an '${bundleTypeName}' value, got ${describeValue(bundle)}.`, context, nodeIndex);
  }
  return entries;
}
function bundleEntries(context, nodeIndex, bundle, index) {
  const out = [];
  bundleEntriesOf(context, nodeIndex, bundleItems(context, nodeIndex, bundle), index, out);
  return out;
}
function bundleEntriesOf(context, nodeIndex, items, index, out) {
  for (const entry of items) {
    if (isObject(entry) && entry.bundle !== void 0) {
      if (!Array.isArray(entry.bundle)) {
        fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
      }
      bundleEntriesOf(context, nodeIndex, entry.bundle, index, out);
      continue;
    }
    const name = isObject(entry) ? entry.value : void 0;
    const path = isObject(entry) ? entry.path : void 0;
    const to = isObject(entry) ? entry.to : void 0;
    const formula = isObject(entry) ? entry.formula : void 0;
    if (typeof name !== "string" || path === void 0 || to === void 0 === (formula === void 0)) {
      fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
    }
    const target = index.qualified.get(name);
    if (target === void 0) {
      fail("nx-ir-environment-name", `An '${bundleTypeName}' entry names '${name}', which the program does not declare.`, context, nodeIndex);
    }
    const fields = Array.isArray(path) ? path.filter((field) => typeof field === "string") : [];
    const source = formula !== void 0 ? { formula: formulaFromData(context.program, formula) } : { value: to };
    out.push({ target, path: fields, source });
  }
}
function readOverrideCells(entry, at) {
  const count = entry[at];
  const flagged = (count & NX_IR_FLAGGED) !== 0;
  let position = at + 1;
  const overrides = [];
  for (let index = 0; index < (count & ~NX_IR_FLAGGED); index += 1) {
    const slot = entry[position];
    const target = slot === NX_IR_NONE ? void 0 : [slot, entry[position + 1]];
    const length = entry[position + 2];
    const path = Array.from(entry.subarray(position + 3, position + 3 + length));
    const value = entry[position + 3 + length];
    position += 4 + length;
    let formula = false;
    if (flagged) {
      formula = entry[position] !== 0;
      position += 1;
    }
    overrides.push({ target, path, value, formula });
  }
  return { overrides, next: position };
}
function evalEnvironmentOverrides(context, nodeIndex, entry, at) {
  const { overrides, next } = readOverrideCells(entry, at);
  return { evaluated: evalOverrideCells(context, nodeIndex, overrides), next };
}
function provideCells(entry) {
  const { overrides, next } = readOverrideCells(entry, 1);
  return { overrides, body: entry[next] };
}
function overrideEntry(context, nodeIndex, override) {
  const value = environmentEntryValues(evalOverrideCells(context, nodeIndex, [override]), true).pop();
  if (value === void 0) {
    fail("nx-ir-malformed", "An override gave no entry.", context, nodeIndex);
  }
  return value;
}
function evalOverrideCells(context, nodeIndex, overrides) {
  const image = context.linked.module.artifact;
  const evaluated = [];
  for (const override of overrides) {
    if (override.target === void 0) {
      const items = bundleItems(context, nodeIndex, evalNode(override.value, context));
      const entries = [];
      bundleEntriesOf(context, nodeIndex, items, environmentIndex(context.program), entries);
      evaluated.push({ bundle: entries, items });
      continue;
    }
    const target = environmentTarget(context, nodeIndex, override.target[0], image.string(override.target[1]));
    const path = override.path.map((field) => image.string(field));
    const source = override.formula ? { formula: captureEnvironmentFormula(context, nodeIndex, override.value) } : { value: evalNode(override.value, context) };
    evaluated.push({ set: { target, path, source } });
  }
  return evaluated;
}
function evalEnvironmentProvide(context, nodeIndex, entry) {
  const { evaluated, next } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
  const entries = environmentEntryValues(evaluated, true);
  const state = context.evaluation.env;
  const layers = state.layers;
  const depth = layers.length;
  state.provided.push({ own: entries, whole: false });
  for (const item of evaluated) {
    if ("set" in item) {
      pushEnvironmentLayer(state, { set: true, key: item.set.target.key, path: item.set.path, source: item.set.source, bundle: false });
    } else {
      for (const { target, path, source } of item.bundle) {
        pushEnvironmentLayer(state, { set: true, key: target.key, path, source, bundle: true });
      }
    }
  }
  let result;
  try {
    result = evalNode(entry[next], context);
  } finally {
    layers.length = depth;
    state.provided.pop();
  }
  return stampEnvironment(context, nodeIndex, result, entries, environmentIndex(context.program));
}
function evalEnvironmentBundle(context, nodeIndex, entry) {
  const { next } = readOverrideCells(entry, 1);
  const entries = [];
  if (next < entry.length) {
    entries.push(...bundleItems(context, nodeIndex, evalNode(entry[next], context)));
  }
  const { evaluated } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
  entries.push(...environmentEntryValues(evaluated, false));
  return originated({ $type: bundleTypeName, [bundleEntriesField]: entries }, context, nodeIndex);
}
function environmentEntryValues(evaluated, nest) {
  const out = [];
  for (const item of evaluated) {
    if ("set" in item) {
      const { target, path, source } = item.set;
      out.push("value" in source ? { value: target.key, path: [...path], to: source.value } : { value: target.key, path: [...path], formula: source.formula.data });
    } else if (nest) {
      out.push({ bundle: [...item.items] });
    } else {
      out.push(...item.items);
    }
  }
  return out;
}
function stampEnvironment(context, nodeIndex, value, entries, index) {
  if (entries.length === 0) {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => stampEnvironment(context, nodeIndex, item, entries, index));
  }
  if (value instanceof NxFragment) {
    return value.with({ stamps: [...entries, ...value.stamps] }).value;
  }
  if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
    return value;
  }
  const type = value.$type;
  if (typeof type === "string" && (type === contentTypeName || index.componentNames.has(type))) {
    charge(context, nodeIndex, 1);
    const existing = value[environmentField];
    const carried = Array.isArray(existing) ? [...entries, ...existing] : [...entries];
    return carryOrigin({ ...value, [environmentField]: carried }, value, context.evaluation);
  }
  const output = {};
  for (const [key, field] of Object.entries(value)) {
    output[key] = stampEnvironment(context, nodeIndex, field, entries, index);
  }
  return carryOrigin(output, value, context.evaluation);
}

// dist/src/templates.js
var NONE2 = 4294967295;
var TNODE_CELLS = 9;
var STATIC_CELLS = 3;
var HOLE_CELLS = 6;
var holeKinds = {
  /** A hole that fills one field. */
  value: 0,
  /** A hole that puts zero or more items into a content list. */
  items: 1,
  /** A hole that computes the default of a field the construction leaves out. */
  default: 2,
  /** A hole that applies a `$spread` binding bag. */
  spread: 3
};
var CONDITIONAL = 1;
var SCALAR = 1;
var ALIAS = 2;
var MARKS = SCALAR | ALIAS;
var Refusal = class {
  message;
  constructor(message) {
    this.message = message;
  }
};
function refuse(message) {
  throw new Refusal(message);
}
function framed(check2, frame) {
  try {
    return check2();
  } catch (error) {
    if (error instanceof Refusal) {
      throw new Refusal(frame(error.message));
    }
    throw error;
  }
}
function hex(value) {
  return `0x${value.toString(16)}`;
}
function readCellTable(cells, start, what) {
  const count = cells[start];
  if (count === void 0) {
    refuse(`the ${what} table is missing`);
  }
  const offsetsEnd = start + count + 2;
  if (offsetsEnd > cells.length) {
    refuse(`the ${what} offsets do not fit their section`);
  }
  const offsets = cells.subarray(start + 1, offsetsEnd);
  let previous = 0;
  for (let index = 0; index < offsets.length; index += 1) {
    const offset = offsets[index];
    if (offset < previous) {
      refuse(`the ${what} offsets decrease`);
    }
    previous = offset;
  }
  if (offsets[0] !== 0) {
    refuse(`the ${what} offsets do not start at zero`);
  }
  const poolEnd = offsetsEnd + previous;
  if (poolEnd > cells.length) {
    refuse(`the ${what} pool does not fit its section`);
  }
  return { table: { count, offsets, pool: cells.subarray(offsetsEnd, poolEnd) }, end: poolEnd };
}
function readTemplatesSection(cells) {
  try {
    const shapes = readCellTable(cells, 0, "shape");
    const templates = readCellTable(cells, shapes.end, "template");
    if (templates.end !== cells.length) {
      refuse("the section has cells after the template table");
    }
    return { shapes: shapes.table, templates: templates.table, linked: [], aliased: [] };
  } catch (error) {
    if (error instanceof Refusal) {
      return error.message;
    }
    throw error;
  }
}
var NO_CELLS = new Uint32Array(0);
function entryOf(table, index) {
  return table.pool.subarray(table.offsets[index], table.offsets[index + 1]);
}
var Cursor2 = class {
  cells;
  what;
  index;
  at = 0;
  constructor(cells, what, index) {
    this.cells = cells;
    this.what = what;
    this.index = index;
  }
  next() {
    const value = this.cells[this.at];
    if (value === void 0) {
      refuse(`${this.what} ${this.index} ends before its layout does`);
    }
    this.at += 1;
    return value;
  }
  /** A count cell and that many elements of `width` cells. */
  list(width) {
    const end = this.at + 1 + this.next() * width;
    if (end > this.cells.length) {
      refuse(`${this.what} ${this.index} ends before its layout does`);
    }
    const cells = this.cells.subarray(this.at, end);
    this.at = end;
    return cells;
  }
  finish() {
    if (this.at !== this.cells.length) {
      refuse(`${this.what} ${this.index} has ${this.cells.length - this.at} cell(s) more than its layout`);
    }
  }
};
var TemplateView = class {
  declaration = 0;
  case = 0;
  handler = 0;
  root = 0;
  tnodes = NO_CELLS;
  statics = NO_CELLS;
  holes = NO_CELLS;
  lists = [];
  tnodeCount = 0;
  staticCount = 0;
  holeCount = 0;
  load(cells, index) {
    const cursor = new Cursor2(cells, "template", index);
    this.declaration = cursor.next();
    this.case = cursor.next();
    this.handler = cursor.next();
    this.root = cursor.next();
    this.tnodes = cursor.list(TNODE_CELLS);
    this.statics = cursor.list(STATIC_CELLS);
    this.holes = cursor.list(HOLE_CELLS);
    const count = cursor.next();
    if (count > cells.length - cursor.at) {
      refuse(`template ${index} ends before its layout does`);
    }
    this.lists.length = 0;
    for (let list = 0; list < count; list += 1) {
      this.lists.push(cursor.list(1));
    }
    cursor.finish();
    this.tnodeCount = this.tnodes.length / TNODE_CELLS;
    this.staticCount = this.statics.length / STATIC_CELLS;
    this.holeCount = this.holes.length / HOLE_CELLS;
  }
};
var NOT_CONSTRUCTION = 0;
var CONSTRUCTION = 1;
var MAYBE_CONSTRUCTION = 2;
var CLASS = 3;
var ITEM = 4;
var KNOWN = 8;
var numberCells = new DataView(new ArrayBuffer(8));
var Context = class {
  image;
  module;
  nodes;
  /** The node table: node `index` is the cells of `pool` from `offsets[index]` to `offsets[index + 1]`. */
  pool;
  offsets;
  names;
  /** What each construction builds, read through the one resolver. */
  resolver;
  classes;
  declarations;
  /** The nodes a spread's bag walk has visited; a node is visited once in the whole section. */
  #walked;
  /**
   * The parts of the construction node {@link parts} read last, as places in `pool`: its kind, the
   * string of the declaration's name or of an element's tag, where its `(name, node)` pairs begin
   * and how many there are, and where its content items begin and how many there are.
   */
  partsKind = 0;
  partsName = 0;
  propertiesAt = 0;
  propertyCount = 0;
  contentAt = 0;
  contentCount = 0;
  constructor(image, module, source) {
    this.image = image;
    this.module = module;
    const nodes = image.cells("nodes");
    this.nodes = nodes.count;
    this.pool = nodes.pool;
    this.offsets = nodes.offsets;
    this.names = module.names;
    this.resolver = new Resolver(source);
    this.classes = takeBytes(this.nodes);
    this.declarations = image.cells("declarations");
  }
  /** The name string `index` spells: the checks compare names, so they need not decode them. */
  string(index) {
    return this.module.name(index);
  }
  /** Cell `at` of node `index`, or `none` past the node's end or the table's. */
  cell(index, at) {
    if (index >= this.nodes) {
      return NONE2;
    }
    const cell2 = this.offsets[index] + at;
    return cell2 < this.offsets[index + 1] ? this.pool[cell2] : NONE2;
  }
  /** The kind of node `index`, or `-1` for no node. */
  kind(index) {
    if (index >= this.nodes) {
      return -1;
    }
    const cell2 = this.offsets[index];
    return cell2 < this.offsets[index + 1] ? this.pool[cell2] : -1;
  }
  /** Whether node `index` is a construction, worked out the first time it is asked. */
  class(index) {
    if (index >= this.nodes) {
      return NOT_CONSTRUCTION;
    }
    let found = this.classes[index];
    if ((found & KNOWN) === 0) {
      found |= KNOWN | this.classify(index);
      this.classes[index] = found;
    }
    return found & CLASS;
  }
  /**
   * Works out every node's class, and which nodes are property values or content items of a
   * construction.
   */
  classifyAll() {
    const classes = this.classes;
    const pool = this.pool;
    const nodes = this.nodes;
    for (let index = 0; index < nodes; index += 1) {
      const found = this.classify(index);
      classes[index] = classes[index] | KNOWN | found;
      if (found === NOT_CONSTRUCTION || !this.parts(index)) {
        continue;
      }
      const propertiesEnd = this.propertiesAt + this.propertyCount * 2;
      for (let at = this.propertiesAt + 1; at < propertiesEnd; at += 2) {
        const value = pool[at];
        if (value < nodes) {
          classes[value] = classes[value] | ITEM;
        }
      }
      const contentEnd = this.contentAt + this.contentCount;
      for (let at = this.contentAt; at < contentEnd; at += 1) {
        const value = pool[at];
        if (value < nodes) {
          classes[value] = classes[value] | ITEM;
        }
      }
    }
  }
  /** The constant a `number` node names: its kind, with its two cells in `numberCells`. */
  #constant(index) {
    const constant = this.cell(index, 1);
    if (constant >= this.image.entryCount("constants")) {
      return void 0;
    }
    const entry = this.image.entry("constants", constant);
    numberCells.setUint32(0, entry[1] ?? 0, true);
    numberCells.setUint32(4, entry[2] ?? 0, true);
    return entry[0];
  }
  /**
   * Whether `number` node `index` holds a value normalization at a `float32` field accepts: an
   * `int` or `float` constant that is not an integral value inexact as a `float32`.
   */
  isFloat32Value(index) {
    switch (this.#constant(index)) {
      case constantKinds.int:
        return isFloat32Value(Number(numberCells.getBigInt64(0, true)));
      case constantKinds.float:
        return isFloat32Value(numberCells.getFloat64(0, true));
      default:
        return false;
    }
  }
  /** Node `index` as a literal, when it is one a static entry may hold. */
  literal(index) {
    switch (this.kind(index)) {
      case nodeKinds.bool:
        return { kind: "bool" };
      case nodeKinds.string:
        return { kind: "string" };
      case nodeKinds.number:
        switch (this.#constant(index)) {
          case void 0:
            return void 0;
          case constantKinds.int: {
            const value = numberCells.getBigInt64(0, true);
            return { kind: "int", value, wide: Number(value) };
          }
          case constantKinds.float:
            return { kind: "float", value: numberCells.getFloat64(0, true) };
          default:
            return { kind: "bigint" };
        }
      case nodeKinds.array:
        return this.cell(index, 1) === 0 ? { kind: "emptyArray" } : void 0;
      case nodeKinds.unionCase:
        return this.resolver.isConstantCase(index) ? { kind: "case" } : void 0;
      default:
        return void 0;
    }
  }
  /**
   * Reads the parts of node `index` into this context when it is of a construction kind and its
   * lists lie inside it, and returns whether it did.
   */
  parts(index) {
    if (index >= this.nodes) {
      return false;
    }
    const pool = this.pool;
    const start = this.offsets[index];
    const end = this.offsets[index + 1];
    const kind = start < end ? pool[start] : -1;
    let at;
    switch (kind) {
      case nodeKinds.record:
      case nodeKinds.component:
      case nodeKinds.element:
        at = start + 3;
        break;
      case nodeKinds.unionCase:
        at = start + 4;
        break;
      default:
        return false;
    }
    if (at >= end) {
      return false;
    }
    const propertyCount = pool[at];
    const contentCountAt = at + 1 + propertyCount * 2;
    if (contentCountAt >= end) {
      return false;
    }
    const contentCount = pool[contentCountAt];
    if (contentCountAt + 1 + contentCount > end) {
      return false;
    }
    this.partsKind = kind;
    this.partsName = pool[start + 2];
    this.propertiesAt = at + 1;
    this.propertyCount = propertyCount;
    this.contentAt = contentCountAt + 1;
    this.contentCount = contentCount;
    return true;
  }
  /**
   * Whether a template holds a node of a linked declaration: a template node, or a static entry
   * that is a `unionCase` node.
   */
  namesLinked(template) {
    const tnodes = template.tnodes;
    for (let at = 0; at < tnodes.length; at += TNODE_CELLS) {
      if (this.#linked(tnodes[at])) {
        return true;
      }
    }
    const statics = template.statics;
    for (let at = 2; at < statics.length; at += STATIC_CELLS) {
      if (this.#linked(statics[at])) {
        return true;
      }
    }
    return false;
  }
  #linked(node) {
    const kind = this.kind(node);
    if (kind !== nodeKinds.record && kind !== nodeKinds.component && kind !== nodeKinds.unionCase) {
      return false;
    }
    const slot = this.cell(node, 1);
    return slot !== NONE2 && slot !== 0;
  }
  /** Whether the module's own declaration named by string `name` is an external component. */
  isExternalComponent(name) {
    const index = this.module.declarationIndex(this.string(name));
    if (index === void 0) {
      return false;
    }
    const component = componentCells(this.image.entry("declarations", index));
    return component !== void 0 && (component.flags & componentFlags.external) !== 0;
  }
  classify(index) {
    switch (this.resolver.classify(index)) {
      case NodeClass.NotConstruction:
        return NOT_CONSTRUCTION;
      case NodeClass.Construction:
        return CONSTRUCTION;
      case NodeClass.Unseen:
        return MAYBE_CONSTRUCTION;
    }
  }
  target(index) {
    const target = this.resolver.target(index);
    if (typeof target !== "number") {
      return target;
    }
    if (target === Unresolved.NotConstruction) {
      refuse("the node is not a construction");
    }
    refuse(`node ${index} constructs a declaration the module does not declare`);
  }
  /**
   * The property names the bags a `$spread` value can apply set, nested spreads included, in
   * branch order, as the compiler lists them. Each node is walked once in the whole section.
   */
  bagNames(root, names) {
    this.#walked ??= new Uint8Array(this.nodes);
    const walked = this.#walked;
    const stack = [root];
    for (let index = stack.pop(); index !== void 0; index = stack.pop()) {
      if (index >= this.nodes) {
        continue;
      }
      if (walked[index] !== 0) {
        refuse(`node ${index} is walked twice as a binding bag`);
      }
      walked[index] = 1;
      switch (this.kind(index)) {
        case nodeKinds.if:
          stack.push(this.cell(index, 3), this.cell(index, 2));
          break;
        case nodeKinds.ifIs: {
          const length = this.offsets[index + 1] - this.offsets[index];
          const arms = Math.min(this.cell(index, 2), length);
          const bodies = [];
          let at = 3;
          for (let arm = 0; arm < arms; arm += 1) {
            const body = at + 1 + this.cell(index, at);
            bodies.push(this.cell(index, body));
            at = body + 1;
          }
          stack.push(this.cell(index, at));
          for (let body = bodies.length - 1; body >= 0; body -= 1) {
            stack.push(bodies[body]);
          }
          break;
        }
        case nodeKinds.element: {
          if (this.string(this.cell(index, 2)) !== this.names.bindings || !this.parts(index)) {
            break;
          }
          const pool = this.pool;
          const end = this.propertiesAt + this.propertyCount * 2;
          const spreads = [];
          for (let at = this.propertiesAt; at < end; at += 2) {
            const name = this.string(pool[at]);
            if (name === this.names.spread) {
              spreads.push(pool[at + 1]);
            } else {
              names.push(name);
            }
          }
          for (let spread = spreads.length - 1; spread >= 0; spread -= 1) {
            stack.push(spreads[spread]);
          }
          break;
        }
        default:
          break;
      }
    }
  }
};
var Failure = class {
  message;
  template;
  node;
  constructor(message, template, node) {
    this.message = message;
    this.template = template;
    this.node = node;
  }
};
function validateTemplates(image) {
  const section = image.templatesSection;
  if (section === void 0) {
    return void 0;
  }
  const module = new ImageModule(image, new Names());
  const failure = check(image, section, module, new ImageSource(module), false);
  return failure?.message;
}
function checkLinkedTemplates(module, linked) {
  const image = module.image;
  const section = image.templatesSection;
  if (section === void 0 || section.linked.length === 0 && section.aliased.length === 0) {
    return void 0;
  }
  const failure = check(image, section, module, new ImageSource(module, linked), true);
  if (failure === void 0) {
    return void 0;
  }
  let declaration;
  if (failure.node !== void 0 && failure.node < image.entryCount("nodes")) {
    const name = image.entry("nodes", failure.node)[2];
    if (name !== void 0 && name < image.stringCount) {
      declaration = image.string(name);
    }
  }
  return { template: failure.template, declaration, message: failure.message };
}
function check(image, section, module, source, linking) {
  let template;
  const failed = { node: void 0 };
  let context;
  let scratch;
  let covered;
  try {
    const strings = image.stringCount;
    const made = new Context(image, module, source);
    context = made;
    const nodes = made.nodes;
    const shapes = [];
    const tags = /* @__PURE__ */ new Set();
    for (let index = 0; index < section.shapes.count; index += 1) {
      const cursor = new Cursor2(entryOf(section.shapes, index), "shape", index);
      const tag = cursor.next();
      const names = cursor.list(1);
      cursor.finish();
      let inside = tag < strings;
      for (let name = 0; inside && name < names.length; name += 1) {
        inside = names[name] < strings;
      }
      if (!inside) {
        refuse(`shape ${index} names a string outside the string table`);
      }
      const tagName = made.string(tag);
      if (tags.has(tagName)) {
        refuse(`shape ${index} repeats the tag of an earlier shape`);
      }
      tags.add(tagName);
      const byName = /* @__PURE__ */ new Map();
      for (let position = 0; position < names.length; position += 1) {
        const name = made.string(names[position]);
        if (!byName.has(name)) {
          byName.set(name, position);
        }
      }
      shapes.push({ tag: tagName, names: names.length, byName });
    }
    const view = new TemplateView();
    const buffers = spareScratch ?? new Scratch();
    spareScratch = void 0;
    scratch = buffers;
    if (linking) {
      const aliases = new Aliases(made);
      const linked2 = section.linked;
      const aliased2 = section.aliased;
      let nextLinked = 0;
      let nextAliased = 0;
      while (nextLinked < linked2.length || nextAliased < aliased2.length) {
        const index = Math.min(linked2[nextLinked] ?? Infinity, aliased2[nextAliased] ?? Infinity);
        template = void 0;
        view.load(entryOf(section.templates, index), index);
        template = index;
        failed.node = void 0;
        if (aliased2[nextAliased] === index) {
          nextAliased += 1;
          framed(() => aliases.check(view, failed), (message) => `template ${index}: ${message}`);
        }
        if (linked2[nextLinked] === index) {
          nextLinked += 1;
          failed.node = void 0;
          framed(() => validateTemplate(made, shapes, view, void 0, buffers, failed), (message) => `template ${index}: ${message}`);
        }
      }
      return void 0;
    }
    made.classifyAll();
    const described = takeBytes(nodes);
    covered = described;
    const linked = [];
    const aliased = [];
    buffers.marked = false;
    let previousRoot = -1;
    for (let index = 0; index < section.templates.count; index += 1) {
      template = void 0;
      failed.node = void 0;
      view.load(entryOf(section.templates, index), index);
      template = index;
      framed(() => validateTemplate(made, shapes, view, described, buffers, failed), (message) => `template ${index}: ${message}`);
      template = void 0;
      failed.node = void 0;
      if (previousRoot >= view.root) {
        refuse(`template ${index} is not after the template before it by root`);
      }
      previousRoot = view.root;
      if (made.namesLinked(view)) {
        linked.push(index);
      }
      if (hasAlias(view)) {
        aliased.push(index);
      }
    }
    const listed = image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
    if (buffers.marked !== listed) {
      refuse(listed ? `the module lists '${NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}', but no hole carries a mark` : `a hole carries a mark, which requires the feature '${NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}' the module does not list`);
    }
    const classes = made.classes;
    for (let node = 0; node < nodes; node += 1) {
      const kind = classes[node] & CLASS;
      const count = described[node];
      if (kind === CONSTRUCTION && count === 0) {
        refuse(`node ${node} is a construction that no template node describes`);
      }
      if (kind === NOT_CONSTRUCTION && count >= 1) {
        refuse(`node ${node} is described by a template node but is not a construction`);
      }
      if (count >= 2) {
        refuse(`node ${node} is described by more than one template node`);
      }
    }
    section.linked = linked;
    section.aliased = aliased;
    return void 0;
  } catch (error) {
    if (error instanceof Refusal) {
      return new Failure(error.message, template, template === void 0 ? void 0 : failed.node);
    }
    throw error;
  } finally {
    if (context !== void 0) {
      giveBytes(context.classes);
    }
    if (covered !== void 0) {
      giveBytes(covered);
    }
    if (scratch !== void 0 && scratch.kept()) {
      spareScratch = scratch;
    }
  }
}
var MAX_TYPE_DEPTH = 64;
function componentCells(cells) {
  if (cells[0] !== declarationKinds.component) {
    return void 0;
  }
  const props = fieldCells(cells, 2);
  const state = props === void 0 ? void 0 : fieldCells(cells, props.end);
  if (props === void 0 || state === void 0) {
    return void 0;
  }
  const flags = cells[state.end + 1];
  return flags === void 0 ? void 0 : { props: props.fields, state: state.fields, flags };
}
function hasAlias(view) {
  const holes = view.holes;
  for (let at = 0; at < holes.length; at += HOLE_CELLS) {
    if (holes[at] === holeKinds.value && (holes[at + 5] & ALIAS) !== 0) {
      return true;
    }
  }
  return false;
}
var Aliases = class {
  context;
  /** For each declaration walked: what binds each slot that a node binds. */
  #frames = /* @__PURE__ */ new Map();
  constructor(context) {
    this.context = context;
  }
  /** Confirms every alias mark of `view`, or refuses naming the component node it failed on. */
  check(view, failed) {
    const holes = view.holes;
    for (let index = 0; index < view.holeCount; index += 1) {
      const at = index * HOLE_CELLS;
      if (holes[at] !== holeKinds.value || (holes[at + 5] & ALIAS) === 0) {
        continue;
      }
      const tnode = holes[at + 1];
      if (tnode >= view.tnodeCount) {
        continue;
      }
      const component = view.tnodes[tnode * TNODE_CELLS];
      failed.node = component;
      framed(() => this.#confirm(view.declaration, component, holes[at + 2], holes[at + 4]), (message) => `hole ${index}: ${message}`);
    }
    failed.node = void 0;
  }
  #confirm(declaration, component, field, read) {
    const context = this.context;
    const source = context.resolver.source;
    const module = source.module;
    const image = module.image;
    const names = module.names;
    const declaring = source.moduleFrom(module, context.cell(component, 1));
    if (declaring === void 0) {
      refuse("the component's module is not linked");
    }
    const name = module.name(context.cell(component, 2));
    const componentName = names.text(name);
    const declarationIndex = declaring.declarationIndex(name);
    const cells = declarationIndex === void 0 ? void 0 : componentCells(declaring.image.entry("declarations", declarationIndex));
    if (cells === void 0) {
      refuse(`'${componentName}' is not a component`);
    }
    if ((cells.flags & componentFlags.external) !== 0) {
      refuse(`an alias mark on '${componentName}', which is an external component`);
    }
    if ((field & HANDLER_FIELD) !== 0 || field >= cells.props.length / 4) {
      refuse(`an alias mark on no prop of '${componentName}'`);
    }
    const prop = names.text(declaring.name(cells.props[field * 4]));
    const propType = { module: declaring, index: cells.props[field * 4 + 1] };
    const unconfirmed = (why) => refuse(`the alias mark on prop '${prop}' of '${componentName}' does not hold: ${why}`);
    if (context.kind(read) !== nodeKinds.slot) {
      unconfirmed("its node is not a bare read");
    }
    if (declaration >= image.entryCount("declarations")) {
      unconfirmed("its frame is no declaration");
    }
    const frame = image.entry("declarations", declaration);
    const readSlot = context.cell(read, 1);
    let found = leadingType(module, frame, readSlot);
    let bindings = this.#frames.get(declaration);
    if (bindings === void 0) {
      bindings = frameBindings(image, frame);
      this.#frames.set(declaration, bindings);
    }
    const binders = bindings.get(readSlot);
    if (binders !== void 0 && (found !== void 0 || binders.count > 1)) {
      unconfirmed("its slot has more than one binder in the declaration");
    }
    if (found === void 0) {
      const binding = binders?.loop;
      if (binding?.index === true) {
        if (!isInt(propType)) {
          unconfirmed("a loop index is an int, and the prop is not");
        }
        return;
      }
      if (binding !== void 0) {
        const iterable = context.cell(binding.node, 5);
        const path = pathType(source, module, frame, iterable);
        found = path === void 0 ? void 0 : itemType(path);
      }
    }
    if (found === void 0) {
      return unconfirmed("its node reads no parameter, prop, state field, or loop item over a read of one");
    }
    if (!typesEqual(source, found, propType, 0)) {
      unconfirmed("the read's declared type is not the prop's declared type");
    }
  }
};
function leadingType(module, frame, slot) {
  const at = (fields, index) => {
    const type = fields[index * 4 + 1];
    return type === void 0 ? void 0 : { module, index: type };
  };
  switch (frame[0]) {
    case declarationKinds.function: {
      const params = fieldCells(frame, 2);
      return params !== void 0 && slot < params.fields.length / 4 ? at(params.fields, slot) : void 0;
    }
    case declarationKinds.component: {
      const component = componentCells(frame);
      if (component === void 0) {
        return void 0;
      }
      const props = component.props.length / 4;
      if (slot < props) {
        return at(component.props, slot);
      }
      return slot - props < component.state.length / 4 ? at(component.state, slot - props) : void 0;
    }
    default:
      return void 0;
  }
}
function frameBindings(image, frame) {
  const roots = [];
  const defaults = (fields) => {
    for (let field = 0; field < fields.length / 4; field += 1) {
      roots.push(fields[field * 4 + 2]);
    }
  };
  if (frame[0] === declarationKinds.function) {
    const params = fieldCells(frame, 2);
    if (params !== void 0) {
      defaults(params.fields);
      roots.push(frame[params.end] ?? NONE2);
    }
  } else if (frame[0] === declarationKinds.component) {
    const props = fieldCells(frame, 2);
    const state = props === void 0 ? void 0 : fieldCells(frame, props.end);
    if (props !== void 0 && state !== void 0) {
      defaults(props.fields);
      defaults(state.fields);
      roots.push(frame[state.end] ?? NONE2);
    }
  }
  const bindings = /* @__PURE__ */ new Map();
  const bind = (slot, loop) => {
    if (slot === void 0 || slot === NONE2) {
      return;
    }
    const binders = bindings.get(slot);
    if (binders === void 0) {
      bindings.set(slot, { loop, count: 1 });
    } else {
      binders.count += 1;
      binders.loop ??= loop;
    }
  };
  const seen = /* @__PURE__ */ new Set();
  const count = image.entryCount("nodes");
  const stack = roots.filter((root) => root !== NONE2);
  for (let node = stack.pop(); node !== void 0; node = stack.pop()) {
    if (seen.has(node) || node >= count) {
      continue;
    }
    seen.add(node);
    const cells = image.entry("nodes", node);
    if (cells[0] === nodeKinds.for) {
      bind(cells[1], { node, index: false });
      bind(cells[3], { node, index: true });
    } else if (cells[0] === nodeKinds.forRange) {
      bind(cells[1], void 0);
      bind(cells[3], void 0);
    } else if (cells[0] === nodeKinds.actionHandler) {
      bind(cells[6], void 0);
    }
    stack.push(...nodeChildren(image, node));
  }
  return bindings;
}
function pathType(source, module, frame, node) {
  const image = module.image;
  const count = image.entryCount("nodes");
  const members = [];
  let at = node;
  let type;
  for (; ; ) {
    if (at >= count) {
      return void 0;
    }
    const cells = image.entry("nodes", at);
    if (cells[0] === nodeKinds.slot) {
      type = leadingType(module, frame, cells[1] ?? NONE2);
      break;
    }
    if (cells[0] !== nodeKinds.member) {
      return void 0;
    }
    members.push(module.name(cells[2] ?? NONE2));
    at = cells[1] ?? NONE2;
  }
  for (let member = members.length - 1; member >= 0 && type !== void 0; member -= 1) {
    const holder = type.module;
    if (type.index >= holder.image.entryCount("types")) {
      return void 0;
    }
    const entry = holder.image.entry("types", type.index);
    if (entry[0] !== typeKinds.nominal) {
      return void 0;
    }
    const declaring = source.moduleFrom(holder, entry[1] ?? NONE2);
    const index = declaring?.declarationIndex(holder.name(entry[2] ?? NONE2));
    if (declaring === void 0 || index === void 0) {
      return void 0;
    }
    const record = declaring.image.entry("declarations", index);
    const fields = record[0] === declarationKinds.record ? fieldCells(record, 2) : void 0;
    if (fields === void 0) {
      return void 0;
    }
    type = void 0;
    for (let field = 0; field < fields.fields.length / 4; field += 1) {
      if (declaring.name(fields.fields[field * 4]) === members[member]) {
        type = { module: declaring, index: fields.fields[field * 4 + 1] };
        break;
      }
    }
  }
  return type;
}
function itemType(type) {
  const image = type.module.image;
  if (type.index < image.entryCount("types")) {
    const entry = image.entry("types", type.index);
    if (entry[0] === typeKinds.seq) {
      return { module: type.module, index: entry[1] ?? NONE2 };
    }
  }
  return type;
}
function isInt(type) {
  const image = type.module.image;
  if (type.index >= image.entryCount("types")) {
    return false;
  }
  const entry = image.entry("types", type.index);
  return entry[0] === typeKinds.primitive && type.module.name(entry[1] ?? NONE2) === type.module.names.int;
}
function typesEqual(source, a, b, depth) {
  if (a.module === b.module && a.index === b.index) {
    return true;
  }
  if (depth > MAX_TYPE_DEPTH) {
    return false;
  }
  const aImage = a.module.image;
  const bImage = b.module.image;
  if (a.index >= aImage.entryCount("types") || b.index >= bImage.entryCount("types")) {
    return false;
  }
  const x = aImage.entry("types", a.index);
  const y = bImage.entry("types", b.index);
  const cell2 = (cells, at) => cells[at] ?? NONE2;
  const same = (p, q) => typesEqual(source, { module: a.module, index: p }, { module: b.module, index: q }, depth + 1);
  if (cell2(x, 0) !== cell2(y, 0)) {
    return false;
  }
  switch (cell2(x, 0)) {
    case typeKinds.primitive:
      return a.module.name(cell2(x, 1)) === b.module.name(cell2(y, 1));
    case typeKinds.nominal: {
      const p = source.moduleFrom(a.module, cell2(x, 1));
      const q = source.moduleFrom(b.module, cell2(y, 1));
      return p !== void 0 && p === q && a.module.name(cell2(x, 2)) === b.module.name(cell2(y, 2));
    }
    case typeKinds.seq:
      return cell2(x, 2) === cell2(y, 2) && same(cell2(x, 1), cell2(y, 1));
    case typeKinds.anyFunction:
      return same(cell2(x, 1), cell2(y, 1));
    case typeKinds.function: {
      const count = cell2(x, 2);
      if (count !== cell2(y, 2) || x.length !== y.length || !same(cell2(x, 1), cell2(y, 1))) {
        return false;
      }
      for (let param = 0; param < count; param += 1) {
        const at = 3 + param * 3;
        if (a.module.name(cell2(x, at)) !== b.module.name(cell2(y, at)) || cell2(x, at + 2) !== cell2(y, at + 2) || !same(cell2(x, at + 1), cell2(y, at + 1))) {
          return false;
        }
      }
      return true;
    }
    case typeKinds.constrained: {
      const bound = (p, q) => {
        if (p === NONE2 || q === NONE2) {
          return p === q;
        }
        if (p >= aImage.entryCount("constants") || q >= bImage.entryCount("constants")) {
          return false;
        }
        const pc = aImage.entry("constants", p);
        const qc = bImage.entry("constants", q);
        return pc.length === qc.length && pc.every((value, at) => value === qc[at]);
      };
      return cell2(x, 4) === cell2(y, 4) && bound(cell2(x, 2), cell2(y, 2)) && bound(cell2(x, 3), cell2(y, 3)) && same(cell2(x, 1), cell2(y, 1));
    }
    default:
      return false;
  }
}
var spareScratch;
var spareBytes = [];
var SPARE_MAX = 1 << 20;
function takeBytes(length) {
  for (let at = 0; at < spareBytes.length; at += 1) {
    const spare = spareBytes[at];
    if (spare.buffer.byteLength >= length) {
      spareBytes.splice(at, 1);
      return new Uint8Array(spare.buffer, 0, length).fill(0);
    }
  }
  return new Uint8Array(Math.max(length, 1024)).subarray(0, length);
}
function giveBytes(bytes) {
  if (spareBytes.length < 2 && bytes.buffer.byteLength <= SPARE_MAX) {
    spareBytes.push(bytes);
  }
}
var STATIC_ENTRY = 0;
var HOLE_ENTRY = 1;
var CHILD_ENTRY = 2;
var Scratch = class {
  stack = [];
  childStart = NO_CELLS;
  next = NO_CELLS;
  children = NO_CELLS;
  /** The entries of one template node: each one's node, kind, index and whether it is used. */
  entryNode = NO_CELLS;
  entryKind = new Uint8Array(0);
  entryIndex = NO_CELLS;
  entryUsed = new Uint8Array(0);
  entryCount = 0;
  /** The entries, sorted by node. */
  order = NO_CELLS;
  /** Each hole's place among the node's property and content entries, `NONE` for a default. */
  ordinals = NO_CELLS;
  /** The fields the node sets. */
  plain = NO_CELLS;
  /** Every `(field, position)` an entry takes, and the places of the list in sorted order. */
  seenField = NO_CELLS;
  seenPosition = NO_CELLS;
  seenOrder = NO_CELLS;
  /** The fields the node's spreads can set. */
  spread = NO_CELLS;
  spreadCount = 0;
  /** A template node's default entries: field, node and flags, flags `-1` for a static. */
  defaultField = NO_CELLS;
  defaultNode = NO_CELLS;
  defaultFlags = new Float64Array(0);
  defaultCount = 0;
  /** Whether some hole checked so far carries a mark. */
  marked = false;
  /** Whether the buffers are small enough to keep for another check. */
  kept() {
    return this.entryNode.length <= SPARE_MAX && this.seenField.length <= SPARE_MAX && this.childStart.length <= SPARE_MAX && this.spread.length <= SPARE_MAX && this.stack.length <= SPARE_MAX;
  }
  /**
   * Makes room for a template node of `entries` entries whose node has `items` properties and
   * content items, and empties the entry list.
   */
  reserve(entries, items) {
    if (this.entryNode.length < entries) {
      const room = Math.max(entries, this.entryNode.length * 2, 16);
      this.entryNode = new Uint32Array(room);
      this.entryKind = new Uint8Array(room);
      this.entryIndex = new Uint32Array(room);
      this.entryUsed = new Uint8Array(room);
      this.order = new Uint32Array(room);
      this.ordinals = new Uint32Array(room);
      this.defaultField = new Uint32Array(room);
      this.defaultNode = new Uint32Array(room);
      this.defaultFlags = new Float64Array(room);
    }
    const seen = entries + items + 1;
    if (this.seenField.length < seen) {
      const room = Math.max(seen, this.seenField.length * 2, 16);
      this.plain = new Uint32Array(room);
      this.seenField = new Uint32Array(room);
      this.seenPosition = new Uint32Array(room);
      this.seenOrder = new Uint32Array(room);
    }
    this.entryCount = 0;
  }
  addEntry(held, kind, index) {
    const entry = this.entryCount;
    this.order[entry] = entry;
    this.entryNode[entry] = held;
    this.entryKind[entry] = kind;
    this.entryIndex[entry] = index;
    this.entryUsed[entry] = 0;
    this.entryCount = entry + 1;
  }
  /** Adds the fields of a spread hole's list to the fields the node's spreads can set. */
  addSpread(list) {
    const count = this.spreadCount + list.length;
    if (this.spread.length < count) {
      const grown = new Uint32Array(Math.max(count, this.spread.length * 2, 16));
      grown.set(this.spread.subarray(0, this.spreadCount));
      this.spread = grown;
    }
    this.spread.set(list, this.spreadCount);
    this.spreadCount = count;
  }
  /** The entry that holds node `held`, when it is not used yet, or `-1`. */
  lookup(held) {
    const order = this.order;
    const entryNode = this.entryNode;
    let low = 0;
    let high = this.entryCount;
    while (low < high) {
      const middle = low + high >>> 1;
      const entry = order[middle];
      const found = entryNode[entry];
      if (found === held) {
        return this.entryUsed[entry] !== 0 ? -1 : entry;
      }
      if (found < held) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    return -1;
  }
};
var SMALL_SORT = 32;
function sortValues(values, count) {
  if (count > SMALL_SORT) {
    values.subarray(0, count).sort();
    return;
  }
  for (let index = 1; index < count; index += 1) {
    const value = values[index];
    let at = index;
    while (at > 0 && values[at - 1] > value) {
      values[at] = values[at - 1];
      at -= 1;
    }
    values[at] = value;
  }
}
function sortBy(order, count, keys, more) {
  if (count > SMALL_SORT) {
    order.subarray(0, count).sort((left, right) => keys[left] - keys[right] || (more === void 0 ? 0 : more[left] - more[right]));
    return;
  }
  for (let index = 1; index < count; index += 1) {
    const place = order[index];
    const key = keys[place];
    let at = index;
    while (at > 0) {
      const before = order[at - 1];
      const beforeKey = keys[before];
      if (beforeKey < key || beforeKey === key && (more === void 0 || more[before] <= more[place])) {
        break;
      }
      order[at] = before;
      at -= 1;
    }
    order[at] = place;
  }
}
function entryCell(template, scratch, entry, which) {
  const index = scratch.entryIndex[entry];
  switch (scratch.entryKind[entry]) {
    case STATIC_ENTRY:
      return template.statics[index * STATIC_CELLS + which];
    case HOLE_ENTRY:
      return template.holes[index * HOLE_CELLS + 2 + which];
    default:
      return template.tnodes[index * TNODE_CELLS + 3 + which];
  }
}
function checkField(field, shape, declared, isComponent) {
  if ((field & RESERVED_FIELD_BIT) !== 0) {
    refuse(`field reference ${hex(field)} sets bit 31`);
  }
  if ((field & HANDLER_FIELD) !== 0 && !isComponent) {
    refuse(`field reference ${hex(field)} sets the handler bit on a node that is not a component`);
  }
  const within = shape !== void 0 ? (field & ~HANDLER_FIELD) >>> 0 < shape.names : declared !== void 0 ? declared.holds(field) : true;
  if (!within) {
    refuse(`field reference ${hex(field)} is outside the field list`);
  }
}
function holds(sorted, count, value) {
  let low = 0;
  let high = count;
  while (low < high) {
    const middle = low + high >>> 1;
    const found = sorted[middle];
    if (found === value) {
      return true;
    }
    if (found < value) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return false;
}
function validateTemplate(context, shapes, template, covered, scratch, failed) {
  const nodes = context.nodes;
  if (template.declaration >= context.declarations.count) {
    refuse(`declaration ${template.declaration} is out of range`);
  }
  if (template.case !== NONE2) {
    const declaration = context.image.entry("declarations", template.declaration);
    const isUnion = declaration[0] === declarationKinds.union;
    if (!isUnion || template.case >= (declaration[2] ?? 0)) {
      refuse(`case ${template.case} is not a case of declaration ${template.declaration}`);
    }
  }
  if (template.handler !== NONE2 && (template.handler >= nodes || context.kind(template.handler) !== nodeKinds.actionHandler)) {
    refuse(`handler ${template.handler} is not an actionHandler node`);
  }
  const count = template.tnodeCount;
  if (count === 0) {
    refuse("the template has no template nodes");
  }
  const tnodes = template.tnodes;
  if (tnodes[0] !== template.root) {
    refuse("the root is not template node 0's node");
  }
  if (tnodes[2] !== NONE2 || tnodes[3] !== NONE2 || tnodes[4] !== NONE2) {
    refuse("template node 0 has a parent");
  }
  const stack = scratch.stack;
  stack.length = 0;
  let statics = 0;
  let holes = 0;
  for (let k = 0; k < count; k += 1) {
    const at = k * TNODE_CELLS;
    if (tnodes[at] >= nodes) {
      refuse(`template node ${k} names node ${tnodes[at]} out of range`);
    }
    if (k > 0) {
      const parent = tnodes[at + 2];
      if (parent === NONE2 || parent >= k || tnodes[at + 3] === NONE2) {
        refuse(`template node ${k} does not follow a parent before it`);
      }
      while (stack[stack.length - 1] !== parent) {
        if (stack.pop() === void 0) {
          refuse(`template node ${k} is not in pre-order`);
        }
      }
    }
    stack.push(k);
    if (tnodes[at + 5] !== statics || tnodes[at + 7] !== holes) {
      refuse(`template node ${k}'s runs do not follow the runs before them`);
    }
    statics += tnodes[at + 6];
    holes += tnodes[at + 8];
    if (statics > NONE2 || holes > NONE2) {
      refuse("a run overflows");
    }
  }
  if (statics !== template.staticCount || holes !== template.holeCount) {
    refuse("the template nodes' runs do not cover the static and hole lists");
  }
  if (scratch.childStart.length < count + 1) {
    scratch.childStart = new Uint32Array(count + 1);
    scratch.next = new Uint32Array(count + 1);
    scratch.children = new Uint32Array(count);
  }
  const childStart = scratch.childStart;
  childStart.fill(0, 0, count + 1);
  for (let k = 1; k < count; k += 1) {
    const parent = tnodes[k * TNODE_CELLS + 2];
    childStart[parent + 1] = childStart[parent + 1] + 1;
  }
  for (let k = 0; k < count; k += 1) {
    childStart[k + 1] = childStart[k + 1] + childStart[k];
  }
  const next = scratch.next;
  next.set(childStart.subarray(0, count + 1));
  const children = scratch.children;
  for (let k = 1; k < count; k += 1) {
    const parent = tnodes[k * TNODE_CELLS + 2];
    children[next[parent]] = k;
    next[parent] = next[parent] + 1;
  }
  for (let k = 0; k < count; k += 1) {
    const node = tnodes[k * TNODE_CELLS];
    if (covered !== void 0 && covered[node] < 255) {
      covered[node] = covered[node] + 1;
    }
    failed.node = node;
    try {
      validateTnode(context, shapes, template, k, scratch);
    } catch (error) {
      if (error instanceof Refusal) {
        throw new Refusal(`template node ${k} (node ${node}): ${error.message}`);
      }
      throw error;
    }
  }
}
function validateTnode(context, shapes, template, k, scratch) {
  const nodes = context.nodes;
  const names = context.names;
  const pool = context.pool;
  const tnodes = template.tnodes;
  const staticCells = template.statics;
  const holeCells = template.holes;
  const at = k * TNODE_CELLS;
  const node = tnodes[at];
  const shapeIndex = tnodes[at + 1];
  const staticStart = tnodes[at + 5];
  const staticEnd = staticStart + tnodes[at + 6];
  const holeStart = tnodes[at + 7];
  const holeEnd = holeStart + tnodes[at + 8];
  if (context.class(node) === NOT_CONSTRUCTION || !context.parts(node)) {
    refuse("the node is not a construction");
  }
  const partsKind = context.partsKind;
  const partsName = context.partsName;
  const propertiesAt2 = context.propertiesAt;
  const propertyCount = context.propertyCount;
  const contentAt2 = context.contentAt;
  const contentCount = context.contentCount;
  if (k === 0 && (context.classes[node] & ITEM) !== 0) {
    refuse(`the root, node ${node}, is a property value or content item of another construction`);
  }
  const target = context.target(node);
  const isComponent = partsKind === nodeKinds.component;
  const declared = target.kind === "declared" ? target.declared : void 0;
  const unseen = target.kind === "unseen";
  let shape;
  if (partsKind === nodeKinds.element) {
    shape = shapes[shapeIndex];
    if (shape === void 0) {
      refuse("an element has no shape");
    }
    if (shape.tag !== context.string(partsName)) {
      refuse("the shape is not the shape of the element's tag");
    }
  } else if (shapeIndex !== NONE2) {
    refuse("a node that is not an element names a shape");
  }
  let previousField = -1;
  let previousPosition = -1;
  for (let index = staticStart; index < staticEnd; index += 1) {
    const field = staticCells[index * STATIC_CELLS];
    const position = staticCells[index * STATIC_CELLS + 1];
    const entryNode2 = staticCells[index * STATIC_CELLS + 2];
    checkField(field, shape, declared, isComponent);
    if (entryNode2 >= nodes) {
      refuse(`static entry ${index} names a node out of range`);
    }
    validateStaticNode(context, index, entryNode2, position !== NONE2);
    if (declared !== void 0) {
      const facts = declared.field(field);
      if (facts !== void 0 && facts.item === ItemKind.Primitive && facts.primitive === names.float32 && context.kind(entryNode2) === nodeKinds.number && !context.isFloat32Value(entryNode2)) {
        refuse(`static entry ${index}: node ${entryNode2} is not a value a float32 field takes`);
      }
      if (declared.linked && facts !== void 0) {
        const literal = context.literal(entryNode2);
        if (literal === void 0 || !literalIsValue(names, literal, facts)) {
          refuse(`static entry ${index}: node ${entryNode2} is not the value of field ${field} at its type`);
        }
      }
    }
    if (previousField > field || previousField === field && previousPosition >= position) {
      refuse(`static entry ${index} is not after the one before it by field and position`);
    }
    previousField = field;
    previousPosition = position;
  }
  for (let index = holeStart; index < holeEnd; index += 1) {
    const cell2 = index * HOLE_CELLS;
    const kind = holeCells[cell2];
    const field = holeCells[cell2 + 2];
    const position = holeCells[cell2 + 3];
    const holeNode = holeCells[cell2 + 4];
    const extra = holeCells[cell2 + 5];
    if (holeCells[cell2 + 1] !== k) {
      refuse(`hole ${index} names another template node`);
    }
    if (holeNode !== NONE2 && holeNode >= nodes) {
      refuse(`hole ${index} names a node out of range`);
    }
    switch (kind) {
      case holeKinds.value:
      case holeKinds.items:
        checkField(field, shape, declared, isComponent);
        if (holeNode === NONE2 || (extra & ~MARKS) !== 0) {
          refuse(`hole ${index} has no node or carries a bit that is no mark`);
        }
        if (context.class(holeNode) === CONSTRUCTION) {
          refuse(`hole ${index} names node ${holeNode}, a construction, which belongs in a template node`);
        }
        break;
      case holeKinds.default:
        checkField(field, shape, declared, isComponent);
        if ((extra & ~CONDITIONAL) !== 0 || position !== NONE2) {
          refuse(`default hole ${index} has a position or unknown flags`);
        }
        break;
      case holeKinds.spread: {
        if (field !== NONE2 || holeNode === NONE2) {
          refuse(`spread hole ${index} names a field or no node`);
        }
        const fields = template.lists[extra];
        if (fields === void 0) {
          refuse(`spread hole ${index}'s field list is out of range`);
        }
        for (let listed = 0; listed < fields.length; listed += 1) {
          checkField(fields[listed], shape, declared, isComponent);
        }
        break;
      }
      default:
        refuse(`hole ${index} is of kind ${kind}, which is not one`);
    }
  }
  const childrenStart = scratch.childStart[k];
  const childrenEnd = scratch.childStart[k + 1];
  scratch.reserve(staticEnd - staticStart + (holeEnd - holeStart) + (childrenEnd - childrenStart), propertyCount + contentCount);
  const entryNode = scratch.entryNode;
  const entryKind = scratch.entryKind;
  const entryIndex = scratch.entryIndex;
  const entryUsed = scratch.entryUsed;
  const order = scratch.order;
  for (let index = staticStart; index < staticEnd; index += 1) {
    scratch.addEntry(staticCells[index * STATIC_CELLS + 2], STATIC_ENTRY, index);
  }
  for (let index = holeStart; index < holeEnd; index += 1) {
    const held = holeCells[index * HOLE_CELLS + 4];
    if (held !== NONE2) {
      scratch.addEntry(held, HOLE_ENTRY, index);
    }
  }
  const children = scratch.children;
  for (let child = childrenStart; child < childrenEnd; child += 1) {
    scratch.addEntry(tnodes[children[child] * TNODE_CELLS], CHILD_ENTRY, children[child]);
  }
  const entryCount = scratch.entryCount;
  sortBy(order, entryCount, entryNode, void 0);
  for (let index = 1; index < entryCount; index += 1) {
    if (entryNode[order[index - 1]] === entryNode[order[index]]) {
      refuse(`node ${entryNode[order[index]]} is held by two entries`);
    }
  }
  const ordinals = scratch.ordinals;
  ordinals.fill(NONE2, 0, holeEnd - holeStart);
  const plain = scratch.plain;
  const seenField = scratch.seenField;
  const seenPosition = scratch.seenPosition;
  let plainCount = 0;
  let seenCount = 0;
  scratch.spreadCount = 0;
  for (let position = 0; position < propertyCount; position += 1) {
    const name = context.string(pool[propertiesAt2 + position * 2]);
    const value = pool[propertiesAt2 + position * 2 + 1];
    if (name === names.spread) {
      const entry2 = scratch.lookup(value);
      if (entry2 === -1 || entryKind[entry2] !== HOLE_ENTRY || holeCells[entryIndex[entry2] * HOLE_CELLS] !== holeKinds.spread || holeCells[entryIndex[entry2] * HOLE_CELLS + 3] !== position) {
        refuse(`property ${position} is not one spread hole`);
      }
      entryUsed[entry2] = 1;
      const index = entryIndex[entry2];
      ordinals[index - holeStart] = position;
      const list = template.lists[holeCells[index * HOLE_CELLS + 5]];
      scratch.addSpread(list);
      if (!unseen) {
        const bagNames = [];
        context.bagNames(value, bagNames);
        const expected2 = [];
        const listed = /* @__PURE__ */ new Set();
        for (const bagName of bagNames) {
          const field2 = shape !== void 0 ? shape.byName.get(bagName) : declared?.reference(bagName);
          if (field2 === void 0) {
            refuse(`a bag of property ${position} sets '${names.text(bagName)}', which names no field`);
          }
          if (!listed.has(field2)) {
            listed.add(field2);
            expected2.push(field2);
          }
        }
        let same = list.length === expected2.length;
        for (let item = 0; same && item < expected2.length; item += 1) {
          same = list[item] === expected2[item];
        }
        if (!same) {
          refuse(`spread hole ${index}'s field list is not the fields its bags set`);
        }
      }
      continue;
    }
    const entry = scratch.lookup(value);
    if (entry === -1 || entryKind[entry] === HOLE_ENTRY && holeCells[entryIndex[entry] * HOLE_CELLS] !== holeKinds.value) {
      refuse(`property ${position} ('${names.text(name)}') is not held by one value entry`);
    }
    const field = entryCell(template, scratch, entry, 0);
    if (entryCell(template, scratch, entry, 1) !== NONE2) {
      refuse(`property ${position} has a content position`);
    }
    const expected = shape !== void 0 ? shape.byName.get(name) : declared?.reference(name);
    if (expected !== void 0 && expected !== field) {
      refuse(`property ${position} ('${names.text(name)}') is field ${hex(expected)}, not ${hex(field)}`);
    }
    if (expected === void 0 && !unseen) {
      refuse(`property ${position} ('${names.text(name)}') names no field`);
    }
    plain[plainCount] = field;
    plainCount += 1;
    seenField[seenCount] = field;
    seenPosition[seenCount] = NONE2;
    seenCount += 1;
    entryUsed[entry] = 1;
    if (entryKind[entry] === HOLE_ENTRY) {
      ordinals[entryIndex[entry] - holeStart] = position;
    }
  }
  if (contentCount > 0) {
    let contentField;
    let contentMany = false;
    if (shape !== void 0) {
      contentField = shape.byName.get(names.content);
      if (contentField === void 0) {
        refuse("the element's shape has no content");
      }
      contentMany = true;
    } else if (declared !== void 0) {
      if (declared.contentField === -1) {
        refuse("the node has content but its declaration no content field");
      }
      contentField = declared.contentField;
      contentMany = declared.contentMany;
    }
    const single = contentCount === 1;
    let contentReference = contentField;
    for (let position = 0; position < contentCount; position += 1) {
      const entry = scratch.lookup(pool[contentAt2 + position]);
      const holeKind = entry !== -1 && entryKind[entry] === HOLE_ENTRY ? holeCells[entryIndex[entry] * HOLE_CELLS] : -1;
      if (entry === -1 || holeKind !== -1 && holeKind !== holeKinds.value && holeKind !== holeKinds.items) {
        refuse(`content item ${position} is not held by one content entry`);
      }
      const field = entryCell(template, scratch, entry, 0);
      const entryPosition = entryCell(template, scratch, entry, 1);
      const positioned = contentField !== void 0 ? contentMany || !single : entryPosition !== NONE2 || !single;
      if (entryPosition !== (positioned ? position : NONE2)) {
        refuse(`content item ${position} is at the wrong position`);
      }
      if (holeKind !== -1) {
        const items = holeKind === holeKinds.items;
        if (items !== positioned) {
          refuse(`content item ${position} is a ${items ? "items" : "value"} hole where the other kind belongs`);
        }
        ordinals[entryIndex[entry] - holeStart] = propertyCount + position;
      }
      contentReference ??= field;
      if (contentReference !== field) {
        refuse(`content item ${position} is not in the content field`);
      }
      seenField[seenCount] = field;
      seenPosition[seenCount] = entryPosition;
      seenCount += 1;
      entryUsed[entry] = 1;
    }
    if (contentReference !== void 0) {
      plain[plainCount] = contentReference;
      plainCount += 1;
    }
  }
  sortValues(plain, plainCount);
  for (let index = 1; index < plainCount; index += 1) {
    if (plain[index - 1] === plain[index]) {
      refuse(`field ${hex(plain[index])} is set twice`);
    }
  }
  const spreadSet = scratch.spread;
  const spreadCount = scratch.spreadCount;
  sortValues(spreadSet, spreadCount);
  for (let index = holeStart; index < holeEnd; index += 1) {
    const cell2 = index * HOLE_CELLS;
    const kind = holeCells[cell2];
    const extra = holeCells[cell2 + 5];
    if (kind !== holeKinds.value && kind !== holeKinds.items || (extra & MARKS) === 0) {
      continue;
    }
    scratch.marked = true;
    const field = holeCells[cell2 + 2];
    const holeNode = holeCells[cell2 + 4];
    const spread = holds(spreadSet, spreadCount, field);
    if ((extra & SCALAR) !== 0) {
      if (kind === holeKinds.value && declared !== void 0 && declared.field(field)?.many === true) {
        refuse(`hole ${index} is marked scalar on a field that admits many values`);
      }
      if (partsKind !== nodeKinds.element) {
        refuse(`hole ${index} is marked scalar on a node that is not an element`);
      }
      if (spread) {
        refuse(`hole ${index} is marked scalar on a field a spread can set`);
      }
      if (kind === holeKinds.items) {
        switch (context.kind(holeNode)) {
          case nodeKinds.if:
          case nodeKinds.ifIs:
          case nodeKinds.for:
          case nodeKinds.forRange:
          case nodeKinds.array:
          case nodeKinds.envProvide:
            refuse(`items hole ${index} is marked scalar, but its node ${holeNode} forms a block`);
        }
      }
    }
    if ((extra & ALIAS) !== 0) {
      if (kind !== holeKinds.value || !isComponent || (field & HANDLER_FIELD) !== 0) {
        refuse(`hole ${index} is marked alias, but it is not a value hole of a component's prop`);
      }
      if (spread) {
        refuse(`hole ${index} is marked alias on a prop a spread can set`);
      }
      if (context.kind(holeNode) !== nodeKinds.slot) {
        refuse(`hole ${index} is marked alias, but its node ${holeNode} is not a bare read`);
      }
      if (partsName !== NONE2 && context.cell(node, 1) === 0 && context.isExternalComponent(partsName)) {
        refuse(`hole ${index} is marked alias on an external component`);
      }
    }
  }
  for (let index = 0; index < entryCount; index += 1) {
    const entry = order[index];
    if (entryUsed[entry] !== 0) {
      continue;
    }
    if (entryKind[entry] === CHILD_ENTRY) {
      refuse(`child template node ${entryIndex[entry]} holds no property or content item`);
    }
    if (entryKind[entry] === HOLE_ENTRY && holeCells[entryIndex[entry] * HOLE_CELLS] !== holeKinds.default) {
      refuse(`hole ${entryIndex[entry]} holds no property or content item`);
    }
  }
  let lastOrdinal = -1;
  let lastDefault = -1;
  for (let index = holeStart; index < holeEnd; index += 1) {
    if (holeCells[index * HOLE_CELLS] === holeKinds.default) {
      const field = holeCells[index * HOLE_CELLS + 2];
      if (lastDefault >= field) {
        refuse(`default hole ${index} is not after the default hole before it by field`);
      }
      lastDefault = field;
    } else {
      const ordinal = ordinals[index - holeStart];
      if (lastDefault !== -1 || lastOrdinal >= ordinal) {
        refuse(`hole ${index} is out of the order of the entries the holes hold`);
      }
      lastOrdinal = ordinal;
    }
  }
  const defaultField = scratch.defaultField;
  const defaultNode = scratch.defaultNode;
  const defaultFlags = scratch.defaultFlags;
  let defaultCount = 0;
  for (let index = 0; index < entryCount; index += 1) {
    const entry = order[index];
    if (entryKind[entry] === STATIC_ENTRY && entryUsed[entry] === 0) {
      const cell2 = entryIndex[entry] * STATIC_CELLS;
      defaultField[defaultCount] = staticCells[cell2];
      defaultNode[defaultCount] = staticCells[cell2 + 2];
      defaultFlags[defaultCount] = -1;
      defaultCount += 1;
    }
  }
  for (let index = holeStart; index < holeEnd; index += 1) {
    if (holeCells[index * HOLE_CELLS] === holeKinds.default) {
      defaultField[defaultCount] = holeCells[index * HOLE_CELLS + 2];
      defaultNode[defaultCount] = holeCells[index * HOLE_CELLS + 4];
      defaultFlags[defaultCount] = holeCells[index * HOLE_CELLS + 5];
      defaultCount += 1;
    }
  }
  scratch.defaultCount = defaultCount;
  for (let index = 0; index < defaultCount; index += 1) {
    const field = defaultField[index];
    if (holds(plain, plainCount, field)) {
      refuse(`field ${hex(field)} has a default entry and another entry`);
    }
    seenField[seenCount] = field;
    seenPosition[seenCount] = NONE2;
    seenCount += 1;
    const flags = defaultFlags[index];
    const conditional = flags !== -1 && (flags & CONDITIONAL) !== 0;
    if (holds(spreadSet, spreadCount, field) !== conditional) {
      refuse(`the default of field ${hex(field)} is ${conditional ? "" : "not "}conditional where a spread ${conditional ? "cannot" : "can"} set it`);
    }
  }
  const seenOrder = scratch.seenOrder;
  for (let index = 0; index < seenCount; index += 1) {
    seenOrder[index] = index;
  }
  sortBy(seenOrder, seenCount, seenField, seenPosition);
  for (let index = 1; index < seenCount; index += 1) {
    const before = seenOrder[index - 1];
    const after = seenOrder[index];
    if (seenField[before] === seenField[after] && seenPosition[before] === seenPosition[after]) {
      refuse(`field ${hex(seenField[after])} at ${hex(seenPosition[after])} has two entries`);
    }
  }
  if (shape !== void 0) {
    if (defaultCount > 0) {
      refuse("an element has a default entry");
    }
  } else if (declared === void 0) {
    linkedDefaults(scratch);
  } else if (declared.update) {
    if (defaultCount > 0) {
      refuse("an update record has a default entry");
    }
  } else {
    if (declared.linked) {
      linkedDefaults(scratch);
    }
    const byField = scratch.seenOrder;
    for (let index = 0; index < defaultCount; index += 1) {
      byField[index] = index;
    }
    sortBy(byField, defaultCount, defaultField, void 0);
    let expected = 0;
    const defaulted = declared.defaulted;
    for (let index = 0; index < defaulted.length; index += 1) {
      const field = defaulted[index];
      if (holds(plain, plainCount, field)) {
        continue;
      }
      expected += 1;
      let low = 0;
      let high = defaultCount;
      while (low < high) {
        const middle = low + high >>> 1;
        if (defaultField[byField[middle]] < field) {
          low = middle + 1;
        } else {
          high = middle;
        }
      }
      const found = low < defaultCount ? byField[low] : -1;
      if (found === -1 || defaultField[found] !== field) {
        refuse(`defaulted field ${field} is left out with 0 default entries`);
      }
      const facts = declared.fields[field];
      if (!declared.linked && !(facts.default === FieldDefault.Local && facts.defaultNode === defaultNode[found])) {
        refuse(`the default entry of field ${field} is not its declared default`);
      }
    }
    if (defaultCount !== expected) {
      refuse("a default entry names a field that is set or has no default");
    }
  }
}
function linkedDefaults(scratch) {
  for (let index = 0; index < scratch.defaultCount; index += 1) {
    if (scratch.defaultFlags[index] === -1 || scratch.defaultNode[index] !== NONE2) {
      refuse("a linked declaration's default is not a default hole with node none");
    }
  }
}
function validateStaticNode(context, entry, index, positioned) {
  switch (context.kind(index)) {
    case nodeKinds.bool:
    case nodeKinds.string:
    case nodeKinds.number:
      return;
    case nodeKinds.array:
      if (context.cell(index, 1) !== 0) {
        break;
      }
      if (positioned) {
        refuse(`static entry ${entry}: node ${index} is an empty array, which yields no item, at a content position`);
      }
      return;
    case nodeKinds.unionCase:
      if (context.class(index) === CONSTRUCTION) {
        refuse(`static entry ${entry}: node ${index} is a union case that is not constant`);
      }
      return;
    default:
      break;
  }
  refuse(`static entry ${entry}: node ${index} is not a literal`);
}

// dist/src/image.js
var NX_IR_SCHEMA_VERSION = 6;
var NX_IR_RUNTIME_ABI = "nx-ir-runtime-v2";
var NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1 = "conditional-properties-v1";
var NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1 = "standard-math-v1";
var NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1 = "update-records-v1";
var NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1 = "property-unions-v1";
var NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1 = "update-intrinsics-v1";
var NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1 = "action-handlers-v1";
var NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1 = "function-values-v1";
var NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1 = "function-reference-type-v1";
var NX_IR_REQUIRED_FEATURE_RANGES_V1 = "ranges-v1";
var NX_IR_REQUIRED_FEATURE_KEYS_V1 = "keys-v1";
var NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1 = "occurrence-v1";
var NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1 = "constraints-v1";
var NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1 = "environment-v1";
var NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2 = "environment-v2";
var NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3 = "environment-v3";
var NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4 = "environment-v4";
var NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1 = "record-keys-v1";
var NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1 = "template-marks-v1";
var FOR_KEY_CELL = 7;
var NX_IR_FLAGGED = 2147483648;
var knownFeatures = /* @__PURE__ */ new Set([
  "standard-color-v2",
  NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
  NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
  NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
  NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
  NX_IR_REQUIRED_FEATURE_RANGES_V1,
  NX_IR_REQUIRED_FEATURE_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
  NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
  NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
  NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1
]);
var NX_IR_NONE = 4294967295;
var magic = 1380538446;
var headerLength = 16;
var directoryEntryLength = 12;
var sectionKinds = {
  strings: 0,
  module: 1,
  types: 2,
  constants: 3,
  nodes: 4,
  declarations: 5,
  debug: 6,
  /** The templates section (`ir-templates`), which describes the node table's constructions. */
  templates: 7
};
var tableSections = {
  types: sectionKinds.types,
  constants: sectionKinds.constants,
  nodes: sectionKinds.nodes,
  declarations: sectionKinds.declarations
};
var decoder2 = new TextDecoder();
var NxIrImage = class _NxIrImage {
  schemaVersion;
  runtimeAbi;
  requiredFeatures;
  /** Slot `0` is the image's own module. */
  modules;
  functionEntrypoints;
  componentEntrypoints;
  #stringOffsets;
  #stringBytes;
  #strings;
  #tables;
  /** The views {@link entry} made, by table and index. */
  #views = {};
  #declarationSpans;
  #nodeSpans;
  #sourceBytes;
  #templates;
  #source;
  constructor(schemaVersion, strings, module, tables, debug, templates) {
    this.schemaVersion = schemaVersion;
    this.#stringOffsets = strings.offsets;
    this.#stringBytes = strings.bytes;
    this.#strings = new Array(strings.offsets.length - 1);
    this.runtimeAbi = module.runtimeAbi;
    this.requiredFeatures = module.requiredFeatures;
    this.modules = module.modules;
    this.functionEntrypoints = module.functionEntrypoints;
    this.componentEntrypoints = module.componentEntrypoints;
    this.#tables = tables;
    this.#declarationSpans = debug?.declarationSpans;
    this.#nodeSpans = debug?.nodeSpans;
    this.#sourceBytes = debug?.sourceBytes;
    this.#templates = templates;
  }
  /**
   * Opens an image, reporting what is wrong with it as diagnostics. A view whose byte offset is
   * not a multiple of four is copied first, since the tables are read as 32-bit cells.
   */
  static open(input, diagnostics) {
    const bytes = alignedBytes(input);
    const fail2 = (message) => {
      diagnostics.push(diagnostic("nx-ir-malformed", `NX IR image is malformed: ${message}.`));
      return void 0;
    };
    if (bytes.byteLength < headerLength) {
      if (bytes.byteLength < 4 || cellAt(bytes, 0) !== magic) {
        diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
        return void 0;
      }
      return fail2("the header is cut short");
    }
    if (cellAt(bytes, 0) !== magic) {
      diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
      return void 0;
    }
    const schemaVersion = cellAt(bytes, 4);
    if (schemaVersion !== NX_IR_SCHEMA_VERSION) {
      diagnostics.push(diagnostic("nx-ir-schema-version", `NX IR schema version ${schemaVersion} is not supported; this runtime reads schema version ${NX_IR_SCHEMA_VERSION}.`));
      return void 0;
    }
    const total = cellAt(bytes, 8);
    if (total !== bytes.byteLength) {
      return fail2(`the header says the image is ${total} bytes but ${bytes.byteLength} were given`);
    }
    const directoryCount = cellAt(bytes, 12);
    const directoryEnd = headerLength + directoryCount * directoryEntryLength;
    if (directoryEnd > bytes.byteLength) {
      return fail2(`the directory of ${directoryCount} entries does not fit the image`);
    }
    const sections = /* @__PURE__ */ new Map();
    for (let entry = 0; entry < directoryCount; entry += 1) {
      const at = headerLength + entry * directoryEntryLength;
      const kind = cellAt(bytes, at);
      const offset = cellAt(bytes, at + 4);
      const length = cellAt(bytes, at + 8);
      if (offset % 4 !== 0 || length % 4 !== 0) {
        return fail2(`section ${kind} is not four-byte aligned`);
      }
      if (offset < directoryEnd || offset + length > bytes.byteLength) {
        return fail2(`section ${kind} lies outside the image`);
      }
      if (kind > sectionKinds.templates) {
        continue;
      }
      if (sections.has(kind)) {
        return fail2(`section ${kind} is listed twice`);
      }
      sections.set(kind, bytes.subarray(offset, offset + length));
    }
    for (const kind of [sectionKinds.strings, sectionKinds.module, ...Object.values(tableSections)]) {
      if (!sections.has(kind)) {
        return fail2(`section ${kind} is missing`);
      }
    }
    const strings = readStrings(sections.get(sectionKinds.strings), fail2);
    if (strings === void 0) {
      return void 0;
    }
    const stringCount = strings.offsets.length - 1;
    const tables = {};
    for (const table of Object.keys(tableSections)) {
      const cells = readTable(sections.get(tableSections[table]), table, fail2);
      if (cells === void 0) {
        return void 0;
      }
      tables[table] = cells;
    }
    const module = readModule(sections.get(sectionKinds.module), stringCount, tables.declarations.count, fail2);
    if (module === void 0) {
      return void 0;
    }
    const stringAt = (index) => {
      const start = strings.offsets[index];
      return decoder2.decode(strings.bytes.subarray(start, strings.offsets[index + 1]));
    };
    const debugSection = sections.get(sectionKinds.debug);
    const debug = debugSection === void 0 ? void 0 : readDebug(debugSection, tables.declarations.count, tables.nodes.count, fail2);
    if (debugSection !== void 0 && debug === void 0) {
      return void 0;
    }
    const templatesSection = sections.get(sectionKinds.templates);
    const templates = templatesSection === void 0 ? void 0 : readTemplatesSection(cellsOf(templatesSection));
    if (typeof templates === "string") {
      diagnostics.push(templatesDiagnostic(templates));
      return void 0;
    }
    return new _NxIrImage(schemaVersion, strings, {
      runtimeAbi: stringAt(module.runtimeAbi),
      requiredFeatures: Array.from(module.features, stringAt),
      modules: Array.from({ length: module.modules.length / 4 }, (_, slot) => ({
        identity: stringAt(module.modules[slot * 4]),
        version: stringAt(module.modules[slot * 4 + 1]),
        fingerprint: (BigInt(module.modules[slot * 4 + 2]) | BigInt(module.modules[slot * 4 + 3]) << 32n).toString()
      })),
      functionEntrypoints: module.functionEntrypoints,
      componentEntrypoints: module.componentEntrypoints
    }, tables, debug, templates);
  }
  /** The number of strings in the string table. */
  get stringCount() {
    return this.#strings.length;
  }
  /** String `index`, decoded on first use. The index must be inside the table. */
  string(index) {
    let value = this.#strings[index];
    if (value === void 0) {
      const start = this.#stringOffsets[index];
      value = decoder2.decode(this.#stringBytes.subarray(start, this.#stringOffsets[index + 1]));
      this.#strings[index] = value;
    }
    return value;
  }
  /**
   * The string table as the image holds it, for the runtime's own readers: string `index` is the
   * bytes of `bytes` from `offsets[index]` to `offsets[index + 1]`, in UTF-8.
   */
  get stringTable() {
    return { offsets: this.#stringOffsets, bytes: this.#stringBytes };
  }
  /** The number of entries in `table`. */
  entryCount(table) {
    return this.#tables[table].count;
  }
  /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
  entry(table, index) {
    const { offsets, pool, count } = this.#tables[table];
    if (!(index >= 0 && index < count)) {
      return pool.subarray(offsets[index], offsets[index + 1]);
    }
    const views = this.#views[table] ??= new Array(count);
    return views[index] ??= pool.subarray(offsets[index], offsets[index + 1]);
  }
  /**
   * The offsets and the pool of `table`, for the runtime's own readers of it: entry `index` is the
   * cells of the pool from `offsets[index]` to `offsets[index + 1]`.
   */
  cells(table) {
    return this.#tables[table];
  }
  /** Whether the image carries the templates section. */
  get hasTemplates() {
    return this.#templates !== void 0;
  }
  /**
   * The templates section's two tables, for the runtime's own reader of them; `undefined` without
   * the section. Preparing the module checks every entry.
   */
  get templatesSection() {
    return this.#templates;
  }
  /** The number of templates, or `0` without the section. */
  get templateCount() {
    return this.#templates?.templates.count ?? 0;
  }
  /**
   * Template `index`, its cells read in place: `declaration, case, handler, root`, then the
   * counted lists of template nodes (nine cells each), static entries (three), holes (six) and
   * spread field lists. `undefined` past the table's end or without the section.
   */
  template(index) {
    const table = this.#templates?.templates;
    if (table === void 0 || index >= table.count) {
      return void 0;
    }
    return table.pool.subarray(table.offsets[index], table.offsets[index + 1]);
  }
  /**
   * The template whose root is node `root`, found by binary search over the templates, which are
   * sorted by root.
   */
  templateForRoot(root) {
    const table = this.#templates?.templates;
    if (table === void 0) {
      return void 0;
    }
    let low = 0;
    let high = table.count;
    while (low < high) {
      const middle = low + high >>> 1;
      const at = table.pool[table.offsets[middle] + 3];
      if (at === void 0) {
        return void 0;
      }
      if (at === root) {
        return middle;
      }
      if (at < root) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    return void 0;
  }
  /** Whether the image carries its debug section. */
  get hasDebug() {
    return this.#sourceBytes !== void 0;
  }
  /** The module's source text, when the debug section is present. */
  get source() {
    if (this.#source === void 0 && this.#sourceBytes !== void 0) {
      this.#source = decoder2.decode(this.#sourceBytes);
    }
    return this.#source;
  }
  /** The byte span of declaration `index` in the source, when the debug section records one. */
  declarationSpan(index) {
    return spanAt(this.#declarationSpans, index);
  }
  /** The byte span of node `index` in the source, when the debug section records one. */
  nodeSpan(index) {
    return spanAt(this.#nodeSpans, index);
  }
};
function templatesDiagnostic(message) {
  return diagnostic("nx-ir-templates", `NX IR image's templates section is malformed: ${message}.`);
}
function alignedBytes(input) {
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input);
  }
  if (input.byteOffset % 4 === 0) {
    return input;
  }
  return input.slice();
}
function cellAt(bytes, offset) {
  return (bytes[offset] | bytes[offset + 1] << 8 | bytes[offset + 2] << 16 | bytes[offset + 3] << 24) >>> 0;
}
function cellsOf(bytes, start = 0, end = bytes.byteLength) {
  return new Uint32Array(bytes.buffer, bytes.byteOffset + start, (end - start) / 4);
}
function spanAt(spans, index) {
  if (spans === void 0) {
    return void 0;
  }
  const start = spans[index * 2];
  const end = spans[index * 2 + 1];
  if (start === void 0 || end === void 0 || start === NX_IR_NONE || end === NX_IR_NONE) {
    return void 0;
  }
  return [start, end];
}
function readOffsets(bytes, what, fail2) {
  if (bytes.byteLength < 4) {
    return fail2(`the ${what} section is empty`);
  }
  const count = cellAt(bytes, 0);
  const restStart = 4 + (count + 1) * 4;
  if (restStart > bytes.byteLength) {
    return fail2(`the ${what} offsets do not fit their section`);
  }
  const offsets = cellsOf(bytes, 4, restStart);
  if (offsets[0] !== 0) {
    return fail2(`the ${what} offsets do not start at zero`);
  }
  for (let index = 1; index < offsets.length; index += 1) {
    if (offsets[index] < offsets[index - 1]) {
      return fail2(`the ${what} offsets decrease`);
    }
  }
  return { offsets, restStart };
}
function readStrings(bytes, fail2) {
  const head = readOffsets(bytes, "string", fail2);
  if (head === void 0) {
    return void 0;
  }
  const blobLength = head.offsets[head.offsets.length - 1];
  const padded = Math.ceil(blobLength / 4) * 4;
  if (head.restStart + padded !== bytes.byteLength) {
    return fail2(`the string blob is ${blobLength} bytes but its section leaves ${bytes.byteLength - head.restStart} for it`);
  }
  const blob = bytes.subarray(head.restStart, head.restStart + blobLength);
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(blob);
  } catch {
    return fail2("the string blob is not UTF-8");
  }
  for (const offset of head.offsets) {
    if (offset < blobLength && (blob[offset] & 192) === 128) {
      return fail2(`string offset ${offset} is inside a character`);
    }
  }
  return { offsets: head.offsets, bytes: blob };
}
function readTable(bytes, table, fail2) {
  const head = readOffsets(bytes, table, fail2);
  if (head === void 0) {
    return void 0;
  }
  const pool = cellsOf(bytes, head.restStart);
  const end = head.offsets[head.offsets.length - 1];
  if (end !== pool.length) {
    return fail2(`the ${table} pool is ${pool.length} cells but its offsets end at ${end}`);
  }
  return { count: head.offsets.length - 1, offsets: head.offsets, pool };
}
function readModule(bytes, stringCount, declarationCount, fail2) {
  const cells = cellsOf(bytes);
  let position = 0;
  const next = () => cells[position++];
  const check2 = (what, index, count) => {
    if (index === void 0 || index >= count) {
      fail2(`${what} index ${String(index)} is out of range (the table has ${count})`);
      return false;
    }
    return true;
  };
  const list = (what, count) => {
    const length = next();
    if (length === void 0 || position + length > cells.length) {
      return fail2(`the ${what} list does not fit the module section`);
    }
    const items = cells.subarray(position, position + length);
    position += length;
    for (const item of items) {
      if (!check2(what, item, count)) {
        return void 0;
      }
    }
    return items;
  };
  const runtimeAbi = next();
  if (!check2("runtime ABI string", runtimeAbi, stringCount)) {
    return void 0;
  }
  const features = list("required feature string", stringCount);
  if (features === void 0) {
    return void 0;
  }
  const moduleCount = next();
  if (moduleCount === void 0 || moduleCount === 0) {
    return fail2("the module table is empty");
  }
  if (position + moduleCount * 4 > cells.length) {
    return fail2("the module table does not fit the module section");
  }
  const modules = cells.subarray(position, position + moduleCount * 4);
  position += moduleCount * 4;
  for (let slot = 0; slot < moduleCount; slot += 1) {
    if (!check2("module identity string", modules[slot * 4], stringCount) || !check2("module version string", modules[slot * 4 + 1], stringCount)) {
      return void 0;
    }
  }
  const functionEntrypoints = list("function entrypoint declaration", declarationCount);
  const componentEntrypoints = functionEntrypoints === void 0 ? void 0 : list("component entrypoint declaration", declarationCount);
  if (functionEntrypoints === void 0 || componentEntrypoints === void 0) {
    return void 0;
  }
  if (position !== cells.length) {
    return fail2("the module section has cells after the entrypoints");
  }
  return { runtimeAbi, features, modules, functionEntrypoints, componentEntrypoints };
}
function readDebug(bytes, declarationCount, nodeCount, fail2) {
  const cells = cellsOf(bytes);
  let position = 0;
  const spans = (what, expected) => {
    const count = cells[position++];
    if (count !== expected) {
      return fail2(`the debug section has ${String(count)} ${what} spans for ${expected} ${what}s`);
    }
    if (position + count * 2 > cells.length) {
      return fail2(`the ${what} spans do not fit the debug section`);
    }
    const items = cells.subarray(position, position + count * 2);
    position += count * 2;
    return items;
  };
  const declarationSpans = spans("declaration", declarationCount);
  const nodeSpans = declarationSpans === void 0 ? void 0 : spans("node", nodeCount);
  if (declarationSpans === void 0 || nodeSpans === void 0) {
    return void 0;
  }
  const sourceLength = cells[position++];
  const sourceStart = position * 4;
  if (sourceLength === void 0 || sourceStart + Math.ceil(sourceLength / 4) * 4 !== bytes.byteLength) {
    return fail2("the source does not fit the debug section");
  }
  const sourceBytes = bytes.subarray(sourceStart, sourceStart + sourceLength);
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(sourceBytes);
  } catch {
    return fail2("the source is not UTF-8");
  }
  return { declarationSpans, nodeSpans, sourceBytes };
}
var nodeKinds = {
  bool: 1,
  string: 2,
  number: 3,
  slot: 4,
  reference: 5,
  binary: 6,
  unary: 7,
  call: 8,
  intrinsic: 9,
  standardMath: 26,
  standardColor: 27,
  if: 10,
  ifIs: 11,
  array: 12,
  for: 13,
  member: 14,
  record: 15,
  unionCase: 16,
  element: 17,
  component: 18,
  actionHandler: 19,
  text: 20,
  namedCall: 21,
  forRange: 22,
  /** `x?`: `[23, operand]`, true when the operand holds at least one item. */
  exists: 23,
  /** `x?.m`: `[24, receiver, str]`, the empty value when the receiver is empty and `x.m` otherwise. */
  optionalMember: 24,
  /** `x ?? y`: `[25, left, right]`, the left operand when it holds an item and the right one otherwise. */
  coalesce: 25,
  /** `[28, operand, type, site]`: the operand's value once every item of it lies in the type's interval. */
  check: 28,
  /** `[29, type]`: a pattern-list entry that matches a scrutinee in the type's interval. */
  interval: 29,
  /** `env.name`: `[30, ref]`, the environment value the reference names at the read. */
  envRead: 30,
  /** `provide overrides { body }`: `[31, overrides, body]`. */
  envProvide: 31,
  /** `<env.Update … />`: `[32, overrides, base?]`, the base's entries and the overrides as one bundle value. */
  envUpdate: 32,
  /** A markup formula: `[33, body]`, the `element` or `component` body run where its value is placed. */
  envContent: 33
};
var textTypes = ["int", "int32", "int64", "float32", "float64", "boolean"];
var typeKinds = { primitive: 0, nominal: 1, function: 4, seq: 5, anyFunction: 6, constrained: 7 };
var constrainedFlags = { lowExclusive: 1, highExclusive: 2 };
var numericTypes = ["int", "int32", "int64", "float32", "float64"];
var occurrenceFlags = { empty: 1, many: 2 };
var functionParamFlags = { content: 1, optional: 2 };
var functionResultFlags = { optional: 1 };
var constantKinds = { int: 0, bigint: 1, float: 2 };
var declarationKinds = {
  function: 0,
  value: 1,
  record: 2,
  component: 3,
  union: 4,
  typeAlias: 5,
  /** `env.name`: `[6, name, default, type]`. */
  environment: 6,
  /** The entry module's top-level provides: `[7, "$provides", provides]`. */
  provides: 7
};
var binaryOperators = [
  "add",
  "sub",
  "mul",
  "div",
  "idiv",
  "mod",
  "imod",
  "concat",
  "eq",
  "ne",
  "lt",
  "le",
  "gt",
  "ge",
  "and",
  "or",
  "fadd32",
  "fsub32",
  "fmul32",
  "fdiv32"
];
var unaryOperators = ["neg", "not"];
var intrinsicNames = ["apply", "merge", "diff", "changed"];
var fieldFlags = { content: 1, required: 2 };
var componentFlags = { abstract: 1, external: 2 };
var NxIrRuntimeError = class extends Error {
  diagnostics;
  constructor(diagnostics) {
    super(diagnostics.map((diagnostic2) => diagnostic2.message).join("; "));
    this.name = "NxIrRuntimeError";
    this.diagnostics = diagnostics;
  }
};
function intervalAdmits(interval, value) {
  if (Number.isNaN(value)) {
    return false;
  }
  const { low, high } = interval;
  const above = low === void 0 || (interval.lowExclusive ? value > low : value >= low);
  const below = high === void 0 || (interval.highExclusive ? value < high : value <= high);
  return above && below;
}
function intervalNumberText(interval, value) {
  return interval.float32 ? float32Text(value) : String(value);
}
function intervalText(interval) {
  const bound = (value) => {
    if (interval.integer) {
      return String(value);
    }
    const text = intervalNumberText(interval, value);
    return /[.eNI]/.test(text) ? text : `${text}.0`;
  };
  const { low, high } = interval;
  if (low !== void 0 && high !== void 0) {
    if (!interval.lowExclusive) {
      return `${bound(low)}${interval.highExclusive ? ".." : "..="}${bound(high)}`;
    }
    return `> ${bound(low)} && ${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
  }
  if (low !== void 0) {
    return `${interval.lowExclusive ? ">" : ">="} ${bound(low)}`;
  }
  if (high !== void 0) {
    return `${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
  }
  return "any value";
}
function numberConstant(image, index) {
  const constant = image.entry("constants", index);
  switch (constant[0]) {
    case constantKinds.int:
      return (constant[2] | 0) * 4294967296 + constant[1];
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = constant[1];
      float64Cells[littleEndian ? 1 : 0] = constant[2];
      return float64View[0];
    default:
      return void 0;
  }
}
function constrainedInterval(image, typeIndex) {
  const entry = image.entry("types", typeIndex);
  const base = image.string(image.entry("types", entry[1])[1]);
  const end = (cell2) => cell2 === NX_IR_NONE ? void 0 : numberConstant(image, cell2);
  const low = end(entry[2]);
  const high = end(entry[3]);
  return {
    ...low === void 0 ? {} : { low },
    ...high === void 0 ? {} : { high },
    lowExclusive: (entry[4] & constrainedFlags.lowExclusive) !== 0,
    highExclusive: (entry[4] & constrainedFlags.highExclusive) !== 0,
    integer: base === "int" || base === "int32" || base === "int64",
    float32: base === "float32"
  };
}
function admitsEmpty(ty) {
  return ty.kind === "seq" && ty.mayBeEmpty;
}
function admitsMany(ty) {
  return ty.kind === "seq" && ty.mayBeMany;
}
function isObjectType(ty) {
  return ty.kind === "primitive" && ty.name === "object";
}
function prepareNxIrModule(input) {
  const result = tryPrepareNxIrModule(input);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}
function tryPrepareNxIrModule(input) {
  const diagnostics = [];
  const image = NxIrImage.open(input, diagnostics);
  if (image === void 0) {
    return { ok: false, diagnostics };
  }
  if (image.runtimeAbi !== NX_IR_RUNTIME_ABI) {
    diagnostics.push(diagnostic("nx-ir-runtime-abi", `NX IR runtime ABI '${image.runtimeAbi}' is not supported; this runtime implements '${NX_IR_RUNTIME_ABI}'.`));
  }
  for (const feature of image.requiredFeatures) {
    if (!knownFeatures.has(feature)) {
      diagnostics.push(diagnostic("nx-ir-required-feature", `Unsupported NX IR required feature '${feature}'.`));
    }
  }
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  const reader = new TableReader(image, diagnostics);
  reader.validate();
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  const malformedTemplates = validateTemplates(image);
  if (malformedTemplates !== void 0) {
    return { ok: false, diagnostics: [templatesDiagnostic(malformedTemplates)] };
  }
  const own = image.modules[0];
  const declarations = [];
  const declarationsByName = /* @__PURE__ */ new Map();
  const module = {
    identity: own.identity,
    version: own.version,
    fingerprint: own.fingerprint,
    artifact: image,
    declarations,
    declarationsByName,
    functionEntrypoints: /* @__PURE__ */ new Map(),
    componentEntrypoints: /* @__PURE__ */ new Map(),
    externalReferences: reader.externalReferences,
    nominalShapeSkeletons: /* @__PURE__ */ new Map()
  };
  for (let index = 0; index < image.entryCount("declarations"); index += 1) {
    const declaration = reader.declaration(index, module);
    declarations.push(declaration);
    if (declarationsByName.has(declaration.name)) {
      diagnostics.push(diagnostic("nx-ir-duplicate-declaration", `Module '${own.identity}' declares '${declaration.name}' twice.`));
    }
    declarationsByName.set(declaration.name, declaration);
  }
  for (const [slot, names] of reader.localReferences) {
    if (slot !== 0) {
      continue;
    }
    for (const name of names) {
      if (!declarationsByName.has(name)) {
        diagnostics.push(diagnostic("nx-ir-reference", `Module '${own.identity}' references its own declaration '${name}', which it does not declare.`));
      }
    }
  }
  const entrypoints = (indices, tag, target) => {
    for (const index of indices) {
      const declaration = declarations[index];
      if (declaration === void 0 || declaration.kind.tag !== tag) {
        diagnostics.push(diagnostic("nx-ir-entrypoint", `${tag} entrypoint ${index} is invalid.`));
        continue;
      }
      target.set(declaration.name, declaration);
    }
  };
  entrypoints(image.functionEntrypoints, "function", module.functionEntrypoints);
  entrypoints(image.componentEntrypoints, "component", module.componentEntrypoints);
  indexNominalShapes(declarations, module.nominalShapeSkeletons);
  if (diagnostics.length > 0) {
    return { ok: false, diagnostics };
  }
  return { ok: true, value: module };
}
function indexNominalShapes(declarations, target) {
  const add = (skeleton) => {
    const existing = target.get(skeleton.discriminator);
    if (existing === void 0) {
      target.set(skeleton.discriminator, [skeleton]);
    } else {
      existing.push(skeleton);
    }
  };
  for (const declaration of declarations) {
    const kind = declaration.kind;
    if (kind.tag === "record") {
      add({
        discriminator: declaration.name,
        declarationName: declaration.name,
        fields: kind.fields,
        bases: kind.bases,
        isAbstract: kind.isAbstract
      });
    } else if (kind.tag === "union") {
      for (const unionCase of kind.cases) {
        if (unionCase.isConstant) {
          continue;
        }
        add({
          discriminator: `${declaration.name}.${unionCase.name}`,
          declarationName: declaration.name,
          fields: unionCase.fields,
          bases: kind.bases,
          isAbstract: false
        });
      }
    }
  }
}
var NODES = ["node"];
var OPT_NODES = ["optNode"];
var STRS = ["str"];
var REFS = ["ref"];
var PROPERTY = ["propertyName", "node"];
var FIELD = ["str", "type", "optNode", "int"];
var PARAM = ["str", "type", "int"];
var DECLARED_PARAM = ["str", "type", "optNode", "int"];
var ARM = [{ list: NODES }, "node"];
var UNION_CASE = ["str", { list: FIELD }, "int"];
var EMIT = ["str", "ref"];
var OVERRIDE = ["optRef", { list: STRS }, "node"];
var PROVIDE = ["optRef", { list: STRS }, "node"];
var layouts = {
  types: [
    ["str"],
    ["ref"],
    void 0,
    void 0,
    ["type", { list: PARAM }],
    ["itemType", "occurrence"],
    ["type"],
    ["type", "optConst", "optConst", "int"]
  ],
  constants: [["i64"], ["str"], ["f64"]],
  nodes: [
    void 0,
    ["int"],
    ["str"],
    ["const"],
    ["int", "str"],
    ["ref"],
    ["binary", "node", "node"],
    ["unary", "node"],
    ["node", { list: OPT_NODES }],
    ["intrinsic", { list: NODES }, { list: STRS }],
    ["node", "node", "optNode"],
    ["node", { list: ARM }, "optNode"],
    [{ list: NODES }],
    // A loop's key, behind `keys-v1`, is left out when the loop has none.
    ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
    ["node", "str"],
    ["ref", { list: PROPERTY }, { list: NODES }],
    ["ref", "str", { list: PROPERTY }, { list: NODES }],
    ["int", "str", { list: PROPERTY }, { list: NODES }],
    ["ref", { list: PROPERTY }, { list: NODES }],
    // The environment flag is left out for a handler whose body reads no environment.
    ["ref", "str", "ref", "int", "optRef", "node", { trailing: ["int"] }],
    ["node", "textType"],
    ["node", { list: PROPERTY }],
    // A range loop has a `for`'s layout; only what its iterable evaluates to differs.
    ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
    ["node"],
    ["node", "str"],
    ["node", "node"],
    ["standardMath", { list: NODES }],
    ["standardColor", { list: NODES }],
    ["node", "type", "str"],
    ["type"],
    ["ref"],
    [{ flaggedList: OVERRIDE }, "node"],
    // An `envUpdate`'s base, the bundle whose entries come first, is left out when there is none.
    [{ flaggedList: OVERRIDE }, { trailing: NODES }],
    ["node"]
  ],
  declarations: [
    ["str", { list: DECLARED_PARAM }, "node", "optType", "int"],
    ["str", "node", "optType"],
    // A record's key fields, behind `record-keys-v1`, are left out when the type has no key clause.
    ["str", { list: FIELD }, { list: REFS }, "int", "optRef", { trailing: [{ list: ["int"] }] }],
    ["str", { list: FIELD }, { list: FIELD }, "optNode", "int", { list: EMIT }, "optRef"],
    ["str", { list: UNION_CASE }, { list: REFS }, "optRef"],
    ["str"],
    ["str", "node", "type"],
    ["str", { list: PROVIDE }]
  ]
};
var Cursor = class {
  cells;
  position = 0;
  constructor(cells) {
    this.cells = cells;
  }
  /** The next cell. After validation every read is inside the entry. */
  next() {
    return this.cells[this.position++];
  }
  get finished() {
    return this.position === this.cells.length;
  }
};
var TableReader = class {
  externalReferences = /* @__PURE__ */ new Map();
  localReferences = /* @__PURE__ */ new Map();
  #image;
  #diagnostics;
  /** Whether an entry that uses environment values has been checked against the feature list. */
  #environmentFeature = false;
  #types = /* @__PURE__ */ new Map();
  constructor(image, diagnostics) {
    this.#image = image;
    this.#diagnostics = diagnostics;
  }
  #fail(message) {
    this.#diagnostics.push(diagnostic("nx-ir-malformed", message));
    return false;
  }
  /**
   * Checks a record declaration's trailing key fields: listed behind `record-keys-v1`, not empty,
   * each index a field of the declaration, none twice. The entry's layout has been checked.
   */
  #validateRecordKeys(entry, what) {
    const fields = entry[2];
    const basesAt = 3 + fields * 4;
    const keysAt = basesAt + 4 + entry[basesAt] * 2;
    if (keysAt >= entry.length) {
      return;
    }
    if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1)) {
      this.#fail(`${what} has key fields, which requires the feature '${NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1}' the module does not list.`);
    }
    const keys = entry.subarray(keysAt + 1, keysAt + 1 + entry[keysAt]);
    if (keys.length === 0) {
      this.#fail(`${what} has an empty key-field list.`);
    }
    keys.forEach((index, at) => {
      if (index >= fields) {
        this.#fail(`${what} names key field ${index}, which is not one of its ${fields} fields.`);
      } else if (keys.indexOf(index) !== at) {
        this.#fail(`${what} names key field ${index} twice.`);
      }
    });
  }
  /** Validates every table. Afterwards every index any entry holds is inside the table it names. */
  validate() {
    for (const table of Object.keys(layouts)) {
      for (let index = 0; index < this.#image.entryCount(table); index += 1) {
        this.#validateEntry(table, index);
      }
    }
    if (this.#diagnostics.length === 0) {
      this.#validateIntervalPlacement();
    }
  }
  /** A module whose entries use environment values lists `environment-v1`. */
  #validateEnvironmentFeature(table, kind) {
    const environmental = table === "nodes" ? kind === nodeKinds.envRead || kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate : table === "declarations" && (kind === declarationKinds.environment || kind === declarationKinds.provides);
    if (environmental && !this.#environmentFeature) {
      this.#environmentFeature = true;
      if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1)) {
        this.#fail(`the module uses environment values, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1}' the module does not list.`);
      }
    }
  }
  /** A formula, a bundle in an `envProvide` or an `envUpdate` with a base needs `environment-v2`. */
  #validateEnvironmentFormulaFeature(entry, kind, what) {
    if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2)) {
      return;
    }
    const count = entry[1];
    let uses = (count & NX_IR_FLAGGED) !== 0;
    let position = 2;
    for (let index = 0; index < count && !uses; index += 1) {
      uses = entry[position] === NX_IR_NONE;
      position += 3 + entry[position + 2] + 1;
    }
    uses ||= kind === nodeKinds.envUpdate && entry.length > position;
    if (uses) {
      this.#fail(`${what} holds a formula, a bundle in a provide or a bundle built on another, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2}' the module does not list.`);
    }
  }
  #validateEntry(table, index) {
    const what = `${table.replace(/s$/, "")} ${index}`;
    const entry = this.#image.entry(table, index);
    if (entry.length === 0) {
      this.#fail(`${what} is empty.`);
      return;
    }
    const cursor = new Cursor(entry);
    const kind = cursor.next();
    const layout = layouts[table][kind];
    if (layout === void 0) {
      const retired = table === "types" && (kind === 2 || kind === 3) || table === "nodes" && kind === 0 ? ` (retired with schema 5)` : "";
      this.#fail(`Unknown ${table.replace(/s$/, "")} kind ${kind}${retired} at ${what}.`);
      return;
    }
    const bounds = {
      nodes: table === "nodes" ? index : this.#image.entryCount("nodes"),
      types: table === "types" ? index : this.#image.entryCount("types")
    };
    if (!this.#validateSeq(cursor, layout, bounds, what)) {
      return;
    }
    if (!cursor.finished) {
      this.#fail(`${what} has ${cursor.cells.length - cursor.position} cell(s) more than its layout.`);
      return;
    }
    this.#validateEnvironmentFeature(table, kind);
    if (table === "nodes" && (kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate)) {
      this.#validateEnvironmentFormulaFeature(entry, kind, what);
    }
    if (table === "nodes" && kind === nodeKinds.actionHandler && entry.length > 10) {
      if (entry[10] !== 1) {
        this.#fail(`${what} has an environment flag that is not 1.`);
      } else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3)) {
        this.#fail(`${what} is an action handler that reads the environment, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3}' the module does not list.`);
      }
    }
    if (table === "nodes" && kind === nodeKinds.envContent) {
      const body = this.#image.entry("nodes", entry[1])[0];
      if (body !== nodeKinds.element && body !== nodeKinds.component) {
        this.#fail(`${what} is an envContent node whose body is not an element or component node.`);
      } else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4)) {
        this.#fail(`${what} holds a markup formula, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4}' the module does not list.`);
      }
    }
    if (table === "types" && kind === typeKinds.constrained) {
      this.#validateConstrained(entry, what);
    }
    if (table === "nodes" && (kind === nodeKinds.check || kind === nodeKinds.interval)) {
      const ty = entry[kind === nodeKinds.check ? 2 : 1];
      if (this.#image.entry("types", ty)[0] !== typeKinds.constrained) {
        this.#fail(`${what} names a type that is not a constrained type.`);
      }
    }
    if (table === "declarations" && kind === declarationKinds.record) {
      this.#validateRecordKeys(entry, what);
    }
    if (table === "nodes") {
      this.#validateOccurrenceFeature(entry, kind, what);
      if (kind === nodeKinds.standardColor) {
        if (!this.#image.requiredFeatures.includes("standard-color-v2"))
          this.#fail(`${what} requires standard-color-v2.`);
        if (entry[2] !== nxStandardColorArities[entry[1]])
          this.#fail(`${what} has wrong color arity.`);
      }
      if ((kind === nodeKinds.for || kind === nodeKinds.forRange) && entry.length > FOR_KEY_CELL) {
        if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_KEYS_V1)) {
          this.#fail(`${what} has a key, which requires keys-v1.`);
        }
      }
      if (kind === nodeKinds.standardMath) {
        if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1)) {
          this.#fail(`${what} requires standard-math-v1.`);
        }
        if (entry[2] !== nxStandardMathArities[entry[1]])
          this.#fail(`${what} has wrong standard math arity.`);
      }
    }
  }
  /** A `constrained` type narrows a numeric primitive, and its bounds are number constants. */
  #validateConstrained(entry, what) {
    const base = this.#image.entry("types", entry[1]);
    if (base[0] !== typeKinds.primitive || !numericTypes.includes(this.#image.string(base[1]))) {
      this.#fail(`${what} constrains a type that is not a numeric primitive.`);
      return;
    }
    for (const cell2 of [entry[2], entry[3]]) {
      if (cell2 !== NX_IR_NONE && numberConstant(this.#image, cell2) === void 0) {
        this.#fail(`${what} has a bound that is not a number.`);
        return;
      }
    }
  }
  /** An `interval` node appears only in an `ifIs` arm's pattern list. */
  #validateIntervalPlacement() {
    const patterns = /* @__PURE__ */ new Set();
    const intervals = [];
    for (let index = 0; index < this.#image.entryCount("nodes"); index += 1) {
      const entry = this.#image.entry("nodes", index);
      if (entry[0] === nodeKinds.interval) {
        intervals.push(index);
      } else if (entry[0] === nodeKinds.ifIs) {
        const arms = entry[2];
        let position = 3;
        for (let arm = 0; arm < arms; arm += 1) {
          const count = entry[position];
          for (let pattern = position + 1; pattern < position + 1 + count; pattern += 1) {
            patterns.add(entry[pattern]);
          }
          position += count + 2;
        }
      }
    }
    for (const index of intervals) {
      if (!patterns.has(index)) {
        this.#fail(`node ${index} is an 'interval' node outside an 'ifIs' pattern list.`);
      }
    }
  }
  /**
   * The presence operators and the `{}` pattern are nodes a runtime that predates them has never
   * seen, so a module that carries one lists `occurrence-v1`; one that carries one without listing
   * it is malformed, and says which feature it should have named.
   */
  #validateOccurrenceFeature(entry, kind, what) {
    if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1)) {
      return;
    }
    const operator = kind === nodeKinds.exists ? "exists" : kind === nodeKinds.optionalMember ? "optionalMember" : kind === nodeKinds.coalesce ? "coalesce" : void 0;
    if (operator !== void 0) {
      this.#fail(`${what} is an '${operator}' node, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
      return;
    }
    if (kind !== nodeKinds.ifIs) {
      return;
    }
    const arms = entry[2];
    let position = 3;
    for (let arm = 0; arm < arms; arm += 1) {
      const patterns = entry[position];
      for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
        const node = this.#image.entry("nodes", entry[pattern]);
        if (node.length === 2 && node[0] === nodeKinds.array && node[1] === 0) {
          this.#fail(`${what} matches the '{}' pattern, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
          return;
        }
      }
      position += patterns + 2;
    }
  }
  #validateSeq(cursor, ops, bounds, what) {
    for (const op of ops) {
      if (!this.#validateOp(cursor, op, bounds, what)) {
        return false;
      }
    }
    return true;
  }
  #validateOp(cursor, op, bounds, what) {
    if (typeof op === "object" && "trailing" in op) {
      return cursor.finished || this.#validateSeq(cursor, op.trailing, bounds, what);
    }
    const cell2 = cursor.cells[cursor.position++];
    if (cell2 === void 0) {
      return this.#fail(`${what} ends before its layout does.`);
    }
    const inRange = (name, index, count) => index < count ? true : this.#fail(`${what} ${name} index ${index} is out of range.`);
    if (typeof op === "object" && "flaggedList" in op) {
      const flagged = (cell2 & NX_IR_FLAGGED) !== 0;
      const count = cell2 & ~NX_IR_FLAGGED;
      for (let element = 0; element < count; element += 1) {
        if (!this.#validateSeq(cursor, op.flaggedList, bounds, what)) {
          return false;
        }
        if (flagged && cursor.cells[cursor.position++] === void 0) {
          return this.#fail(`${what} ends before its layout does.`);
        }
      }
      return true;
    }
    if (typeof op === "object" && "list" in op) {
      for (let element = 0; element < cell2; element += 1) {
        if (!this.#validateSeq(cursor, op.list, bounds, what)) {
          return false;
        }
      }
      return true;
    }
    if (typeof op === "object") {
      return this.#fail(`${what} has a layout this reader does not know.`);
    }
    switch (op) {
      case "int":
      case "optSlot":
        return true;
      case "binary":
        return binaryOperators[cell2] !== void 0 || this.#fail(`${what} uses unknown binary operator ${cell2}.`);
      case "unary":
        return unaryOperators[cell2] !== void 0 || this.#fail(`${what} uses unknown unary operator ${cell2}.`);
      case "standardColor":
        return nxStandardColorNames[cell2] !== void 0 || this.#fail(`${what} uses unknown standard color operation ${cell2}.`);
      case "standardMath":
        return nxStandardMathNames[cell2] !== void 0 || this.#fail(`${what} uses unknown standard math operation ${cell2}.`);
      case "intrinsic":
        return intrinsicNames[cell2] !== void 0 || this.#fail(`${what} uses unknown intrinsic ${cell2}.`);
      case "str":
        return inRange("string", cell2, this.#image.stringCount);
      case "textType": {
        if (!inRange("string", cell2, this.#image.stringCount)) {
          return false;
        }
        const name = this.#image.string(cell2);
        return textTypes.includes(name) || this.#fail(`${what} names '${name}', which is not a primitive type with a text form.`);
      }
      case "propertyName":
        if (!inRange("string", cell2, this.#image.stringCount))
          return false;
        return this.#image.string(cell2) !== "$spread" || this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1) || this.#fail(`${what} property spread requires feature 'conditional-properties-v1'.`);
      case "optStr":
        return cell2 === NX_IR_NONE || inRange("string", cell2, this.#image.stringCount);
      case "type":
        return inRange("type", cell2, bounds.types);
      case "itemType": {
        if (!inRange("type", cell2, bounds.types)) {
          return false;
        }
        return this.#image.entry("types", cell2)[0] !== typeKinds.seq || this.#fail(`${what} is a seq type whose item type ${cell2} is itself a seq type.`);
      }
      case "occurrence":
        return cell2 >= 1 && cell2 <= (occurrenceFlags.empty | occurrenceFlags.many) || this.#fail(`${what} carries the occurrence cell ${cell2}, which spells no suffix.`);
      case "const":
        return inRange("constant", cell2, this.#image.entryCount("constants"));
      case "optConst":
        return cell2 === NX_IR_NONE || inRange("constant", cell2, this.#image.entryCount("constants"));
      case "node":
        return inRange("node", cell2, bounds.nodes);
      case "optNode":
        return cell2 === NX_IR_NONE || inRange("node", cell2, bounds.nodes);
      case "optType":
        return cell2 === NX_IR_NONE || inRange("type", cell2, bounds.types);
      case "ref":
      case "optRef": {
        const name = cursor.cells[cursor.position++];
        if (name === void 0) {
          return this.#fail(`${what} ends before its layout does.`);
        }
        if (op === "optRef" && cell2 === NX_IR_NONE) {
          return true;
        }
        if (!inRange("module slot", cell2, this.#image.modules.length) || !inRange("string", name, this.#image.stringCount)) {
          return false;
        }
        this.#reference(cell2, this.#image.string(name));
        return true;
      }
      case "i64":
      case "f64":
        if (cursor.cells[cursor.position++] === void 0) {
          return this.#fail(`${what} ends before its layout does.`);
        }
        return true;
    }
  }
  #reference(slot, name) {
    const table = slot === 0 ? this.localReferences : this.externalReferences;
    let names = table.get(slot);
    if (names === void 0) {
      names = /* @__PURE__ */ new Set();
      table.set(slot, names);
    }
    names.add(name);
    return { slot, name };
  }
  #ref(cursor) {
    const slot = cursor.next();
    return { slot, name: this.#image.string(cursor.next()) };
  }
  #optRef(cursor) {
    const slot = cursor.next();
    const name = cursor.next();
    return slot === NX_IR_NONE ? void 0 : { slot, name: this.#image.string(name) };
  }
  #list(cursor, element) {
    const count = cursor.next();
    const output = [];
    for (let index = 0; index < count; index += 1) {
      output.push(element());
    }
    return output;
  }
  #optNode(cursor) {
    const cell2 = cursor.next();
    return cell2 === NX_IR_NONE ? -1 : cell2;
  }
  #optType(cursor) {
    const cell2 = cursor.next();
    return cell2 === NX_IR_NONE ? void 0 : this.type(cell2);
  }
  type(index) {
    const cached = this.#types.get(index);
    if (cached !== void 0) {
      return cached;
    }
    const entry = this.#image.entry("types", index);
    let prepared;
    switch (entry[0]) {
      case typeKinds.primitive:
        prepared = { kind: "primitive", name: this.#image.string(entry[1]) };
        break;
      case typeKinds.nominal:
        prepared = { kind: "nominal", slot: entry[1], name: this.#image.string(entry[2]) };
        break;
      case typeKinds.seq: {
        const occurrence = entry[2];
        prepared = {
          kind: "seq",
          item: this.type(entry[1]),
          mayBeEmpty: (occurrence & occurrenceFlags.empty) !== 0,
          mayBeMany: (occurrence & occurrenceFlags.many) !== 0
        };
        break;
      }
      case typeKinds.function: {
        const result = this.type(entry[1]);
        const params = [];
        const count = entry[2];
        for (let position = 3; position < 3 + count * 3; position += 3) {
          params.push({
            name: this.#image.string(entry[position]),
            ty: this.type(entry[position + 1]),
            isContent: (entry[position + 2] & functionParamFlags.content) !== 0,
            isOptional: (entry[position + 2] & functionParamFlags.optional) !== 0
          });
        }
        prepared = { kind: "function", params, result };
        break;
      }
      case typeKinds.anyFunction:
        prepared = { kind: "anyFunction", result: this.type(entry[1]) };
        break;
      case typeKinds.constrained:
        prepared = {
          kind: "constrained",
          base: this.#image.string(this.#image.entry("types", entry[1])[1]),
          interval: constrainedInterval(this.#image, index)
        };
        break;
      default:
        fail("nx-ir-malformed", `Unknown type kind ${String(entry[0])} at type ${index}.`);
    }
    this.#types.set(index, prepared);
    return prepared;
  }
  #fields(cursor) {
    return this.#list(cursor, () => {
      const name = this.#image.string(cursor.next());
      const ty = this.type(cursor.next());
      const defaultNode = this.#optNode(cursor);
      const flags = cursor.next();
      return {
        name,
        ty,
        default: defaultNode,
        isContent: (flags & fieldFlags.content) !== 0,
        isRequired: (flags & fieldFlags.required) !== 0
      };
    });
  }
  /** Decodes a validated declaration. */
  declaration(index, module) {
    const cursor = new Cursor(this.#image.entry("declarations", index));
    const kind = cursor.next();
    const name = this.#image.string(cursor.next());
    let prepared;
    switch (kind) {
      case declarationKinds.function: {
        const params = this.#list(cursor, () => {
          const paramName = this.#image.string(cursor.next());
          const ty = this.type(cursor.next());
          const defaultNode = this.#optNode(cursor);
          const flags = cursor.next();
          return {
            name: paramName,
            ty,
            isContent: (flags & functionParamFlags.content) !== 0,
            isOptional: (flags & functionParamFlags.optional) !== 0,
            default: defaultNode
          };
        });
        const body = cursor.next();
        const result = this.#optType(cursor);
        const isOptionalResult = (cursor.next() & functionResultFlags.optional) !== 0;
        prepared = { tag: "function", params, body, result, isOptionalResult };
        break;
      }
      case declarationKinds.value: {
        const value = cursor.next();
        prepared = { tag: "value", value, ty: this.#optType(cursor) };
        break;
      }
      case declarationKinds.record: {
        const fields = this.#fields(cursor);
        const bases = this.#list(cursor, () => this.#ref(cursor));
        const isAbstract = cursor.next() !== 0;
        const updateTarget = this.#optRef(cursor);
        const keyFields = cursor.finished ? [] : this.#list(cursor, () => cursor.next());
        prepared = { tag: "record", fields, bases, isAbstract, updateTarget, keyFields };
        break;
      }
      case declarationKinds.component: {
        const props = this.#fields(cursor);
        const state = this.#fields(cursor);
        const body = this.#optNode(cursor);
        const flags = cursor.next();
        const emits = this.#list(cursor, () => {
          const emitName = this.#image.string(cursor.next());
          return { name: emitName, action: this.#ref(cursor) };
        });
        const stateRecord = this.#optRef(cursor);
        prepared = {
          tag: "component",
          props,
          state,
          body,
          isAbstract: (flags & componentFlags.abstract) !== 0,
          isExternal: (flags & componentFlags.external) !== 0,
          emits,
          stateRecord
        };
        break;
      }
      case declarationKinds.union: {
        const cases = this.#list(cursor, () => {
          const caseName = this.#image.string(cursor.next());
          const fields = this.#fields(cursor);
          return { name: caseName, fields, isConstant: cursor.next() !== 0 };
        });
        const bases = this.#list(cursor, () => this.#ref(cursor));
        const propertyTarget = this.#optRef(cursor);
        prepared = { tag: "union", cases, bases, propertyTarget };
        break;
      }
      case declarationKinds.environment: {
        const defaultNode = cursor.next();
        prepared = { tag: "environment", default: defaultNode, ty: this.type(cursor.next()) };
        break;
      }
      case declarationKinds.provides: {
        const provides = this.#list(cursor, () => {
          const target = this.#optRef(cursor);
          const path = this.#list(cursor, () => this.#image.string(cursor.next()));
          return { target, path, value: cursor.next() };
        });
        prepared = { tag: "provides", provides };
        break;
      }
      default:
        prepared = { tag: "typeAlias" };
        break;
    }
    return { index, name, module, kind: prepared };
  }
};
var float64Cells = new Uint32Array(2);
var float64View = new Float64Array(float64Cells.buffer);
var littleEndian = new Uint8Array(float64Cells.buffer)[0] === 0 && (() => {
  float64Cells[0] = 1;
  const little = new Uint8Array(float64Cells.buffer)[0] === 1;
  float64Cells[0] = 0;
  return little;
})();
function float32Text(value) {
  const target = Math.fround(value);
  if (!Number.isFinite(target) || target === 0) {
    return String(target);
  }
  for (let precision = 1; precision <= 9; precision += 1) {
    const candidate = Number(target.toPrecision(precision));
    if (Math.fround(candidate) === target) {
      return String(candidate);
    }
  }
  return String(target);
}
function fail(code, message, context, nodeIndex) {
  throw new NxIrRuntimeError([diagnostic(code, message, context, nodeIndex)]);
}
function failLimit(limit, message, context, nodeIndex) {
  throw new NxIrRuntimeError([{ ...diagnostic("nx-ir-resource-limit", message, context, nodeIndex), limit }]);
}
function diagnostic(code, message, context, nodeIndex) {
  const output = { severity: "error", code, message };
  if (context !== void 0) {
    const identity = context.linked.module.identity;
    output.declaration = `${identity}::${context.declaration.name}`;
    const span = nodeIndex === void 0 ? void 0 : context.linked.module.artifact.nodeSpan(nodeIndex);
    if (span !== void 0) {
      output.source = { identity, start: span[0], end: span[1] };
    }
  }
  return output;
}

// dist/src/internals.js
var internals_exports = {};
__export(internals_exports, {
  environment: () => environment_exports,
  evaluate: () => evaluate_exports,
  host: () => host_exports,
  image: () => image_exports,
  lifecycle: () => lifecycle_exports,
  limits: () => limits_exports,
  link: () => link_exports
});
export {
  internals_exports as $internals,
  NX_DEFAULT_MAX_CALL_DEPTH,
  NX_DEFAULT_MAX_RANGE_LENGTH,
  NX_IR_NONE,
  NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
  NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
  NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
  NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
  NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
  NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
  NX_IR_REQUIRED_FEATURE_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
  NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
  NX_IR_REQUIRED_FEATURE_RANGES_V1,
  NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
  NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
  NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
  NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
  NX_IR_RUNTIME_ABI,
  NX_IR_SCHEMA_VERSION,
  NX_PRELUDE_MODULE_IDENTITY,
  NX_PRELUDE_VERSION,
  NxEnvironment,
  NxIrImage,
  NxIrRuntimeError,
  applyComponentStatePatch,
  applyUpdate,
  callFunction,
  changedFields,
  colorToSrgb,
  constantKinds,
  constructComponentDescriptor,
  declarationAtOrigin,
  declarationKey,
  declarationKinds,
  diffRecords,
  dispatchComponentActions,
  environment,
  evaluateComponent,
  evaluateFunction,
  float32Text,
  initializeComponent,
  linkNxIrProgram,
  measureInputSize,
  mergeUpdates,
  nodeKinds,
  normalizeComponentState,
  occurrenceFlags,
  prepareNxIrModule,
  prepareNxIrProgram,
  tryLinkNxIrProgram,
  tryPrepareNxIrModule,
  tryPrepareNxIrProgram,
  typeKinds
};
