# BUG-169 and BUG-170 - Resize handles and Replace image

## What was wrong

- BUG-169: resizing scaled every object from its lower-left corner. Only the
  upper-right handle followed the pointer. The other three moved an edge the user
  was not dragging, in the preview and in the saved file.
- BUG-170: EDIT-004 lists replacing an image, but the viewer had no control for it.

## What changed

- One function computes the new rectangle for the preview and for the edit. The
  corner opposite the handle stays.
- Images: after scaling, the image is moved so that corner is unchanged. An image
  that lies on its side is scaled along its own sides.
- Text keeps its font size and wraps at the new width. Dragging the side where the
  lines start moves the block's start; the height follows from the words.
- **Replace image** in the Edit PDF card puts a PNG or JPEG in the place of the
  selected image, as one step that Undo reverses. It is off until an image is
  selected and while text recognition runs. An image used more than once is refused
  with a sentence that says what to do instead.

## Tests

- `every_handle_moves_its_own_corner_and_keeps_the_opposite_one`: four handles, an
  upright image and one on its side; preview, selection and reopened file.
- `dragging_the_left_side_of_text_moves_its_start`: also checks that the same block
  stays selected beside a second one.
- `a_selected_image_is_replaced_in_place`: button state, position, saved pixels
  after reopening, and Undo.
- `only_an_image_used_once_can_be_replaced`: a shared image is refused and the
  document is unchanged.

`focused.log` shows both handle tests failing with the old behaviour and all 64
passing with the fix.

## Stated limits

- The new image is stretched to the old image's rectangle. The button's hint and
  the guide say so.
- Text at an angle other than a quarter turn resizes along its nearest axis.
- The tests call the code behind the file picker; the system picker itself was not
  opened.

## Visual review - 2026-12-23

[states-640.png](states-640.png) and [states-1200.png](states-1200.png): light above
dark; nothing selected, image selected, replaced, refused. Standard:
`docs/design/DESIGN.md` sections 3 to 6.

- Alignment PASS: Replace image shares the row, height and style of Recognize text.
- States PASS: greyed out without an image, normal with one.
- Error PASS: the refusal wraps inside the card in the error colour and is readable
  in both themes; the buttons below stay visible.
- Page PASS: the new image fills the old rectangle, and the page thumbnail follows.
- Width PASS: nothing is cut at 640.
- Limit: at 640 the open Pages drawer lies over part of the image. That is how the
  drawer already worked.
