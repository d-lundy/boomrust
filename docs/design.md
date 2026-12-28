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
- **In Settings,** the version and updates are under General. A dot in the list on the left marks a page that
  needs help (red) or has an update (blue).

## Not yet as the shared page says

Only in the contrast themes of Windows:

- Gray buttons and the track of choices have no `outline`.
- What is marked in a list, the page that is open in Settings, and an icon button that is on are filled with
  `control` or `hover`, not with `selected`.
- Something that can't be used now is at 40% opacity, instead of in `disabled`.
- The ring on a main button has one line, not two.
- The brand gradient stays blue.

## Before a change is done

The list at the end of the shared page counts here too. In a debug build, `BOOMRUST_LOOK=light`, `dark` or
`contrast` picks the look.
