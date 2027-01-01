# The design of boomrust

boomrust and boomzip look and behave like one family. The rules for both, with all colors, sizes and times,
are in the [design.md of boomdesign](https://github.com/d-lundy/boomdesign/blob/v0.3.1/design.md). Read that
first. This page has only what is special to boomrust.

## In the code

- The values come from the library [boomdesign](https://github.com/d-lundy/boomdesign). `Cargo.toml` names its
  version, and the link above has to be the same one.
- [controls.rs](../src/ui/controls.rs) has the controls, and `Colors::of(window)` picks the look: light, dark, or
  the contrast theme of Windows. [motion.rs](../src/ui/motion.rs) has the movements.
- [core/design.rs](../src/core/design.rs) has the colors for what is drawn without GPUI.
- What lies on something marked gets its colors from `Colors::on_marked`, and what can't be used now is built in
  `dimmed`. Both change the colors only in a contrast theme.
- `everything_can_be_seen` in controls.rs checks the contrast of what boomrust uses, and
  `sizes_come_from_the_scheme` that there are no other sizes.
- A value that both apps need belongs in boomdesign. One that only boomrust needs stays here.

## Only in boomrust

- **The editor's dock** is a floating panel with up to three rows of 40. Rows have a `line` between
  them. Tools are icon buttons.
- **A number, color or font** that can be typed looks like a text field, also before the click.
- **Options in the dock** are check marks, because a gray word alone would look like a label.
- **Lines and handles on a picture** are `accent` with a white edge, so that they show on any picture.
- **The frame around a recording** lies outside of the recorded area: 1 empty, 2 `accent`, 1 white. It is
  the same in light and dark. A side without room is missing, so a whole display has no frame.
- **The small capture screen in Settings** is a picture and has its own sizes. So does the real
  capture screen, which is drawn without GPUI. The real one uses the dark `accent`.
- **In the editor's title bar,** the keys on the buttons go first when it gets narrow, then the picture's size,
  then the mark. The width of the texts decides, not the system.
- **The main window** has the areas in a list of 176 on the left, in `window`, and the content on `list`. The open area is filled with
  `selected`, and its sign has the color `focus`.
- **Cards** on a page are `raised` with a `line` around them, and 12 apart. One that can be clicked as a whole turns to `control` under the
  pointer.
- **An area with many things** shows them on the left and one card for the chosen one on the right. Its main button is what most people
  want, and what can't be taken back easily comes last and asks.
- **An empty page or card** says in the middle what will be there, and has the button that starts it.
- **A card on the screen** is `raised` with the corner of a card. It has one title, at most five lines of text, and its main button at
  the end. It is beside what it is about and never on it.
- **The panel at the icon** has the parts of Home in one column: cards to start, rows with their buttons, copies, and the ways on at the
  bottom. It is 340 wide and exactly as high as what it has.
- **What just happened** is said next to where it was clicked, in `focus`, or in `error` with the reason. It stays until the next choice.
- **The first start** has one question, three cards of the same height in the middle, and quiet lines below. What a click does stands at
  the bottom of the card in `focus`.
- **Settings** is a page like the others, with lines of at most 640, because longer ones are hard to follow from a label to its switch.
  What belongs to a switch is right below it, 24 further in. Keys that are not chosen yet are `quiet`, so that the chosen ones stand
  out. A dot at Settings in the list on the left means that something there needs help (red) or that there is an update (blue).

## Before a change is done

The list at the end of the shared page counts here too. In a debug build, `BOOMRUST_LOOK=light`, `dark`,
`contrast` (a dark contrast theme) or `desert` (a light one) picks the look.
