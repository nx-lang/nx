## MODIFIED Requirements

### Requirement: DrawnUI's properties edit with DrawnUI's ranges and choices
The catalog's visualizer module SHALL give editor hints to the properties DrawnUI bounds or whose
values fall on a scale, on the base that declares each so its controls inherit them, or on each
layout container where that base is generic: a range and step for opacity and the ratio properties
(`0` to `1`), whole-number steps from `0` for grid placement, whole-number steps
for `MaxLines` and `ZIndex`, no range where DrawnUI uses values outside one (`-1` sizes, negative
scales and spacing), a range and step of `100` for `FontWeight`, choices on a scale for
`FontSize` and the spacing properties, the font names both of the fiddle's engines register as
choices for `FontFamily`, and multiline text for a
label's and an editor's `Text`. Every hint SHALL fit its property's type.

#### Scenario: Opacity stays in range
- **WHEN** the visitor steps `Opacity=0.95` up twice in Visual
- **THEN** the value SHALL become `1` and step no further

#### Scenario: A font from the fiddle
- **WHEN** the visitor opens the `FontFamily` field of a `SkiaLabel` in Visual
- **THEN** its list SHALL offer `FontText` and `FontTextTitle`, and any other name SHALL still be typeable

#### Scenario: Layout options as buttons
- **WHEN** the visitor clicks `HorizontalOptions=Center` in Visual
- **THEN** the cases `Start`, `Center`, `End` and `Fill` SHALL show as one row of buttons

#### Scenario: Fonts kept in step
- **WHEN** both engines register a font name the module's `FontFamily` choices do not list, or a
  choice names a font one engine does not register
- **THEN** the NX tests SHALL fail naming the font
