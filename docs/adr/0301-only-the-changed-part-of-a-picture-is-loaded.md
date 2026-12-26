# 0301: Only the changed part of a picture is loaded

Status: Accepted; what rule 3 says about a part named on a stretched surface is replaced by 0412

## Context

An app that draws with the processor gives Bach its pictures in ordinary memory. Bach copies each one to the graphics card before it can draw it. Until now it copied the whole picture each time, also when the app had changed one letter in it.

On that laptop (2026-12-23) the counters of ADR 0300 showed what that costs. For about 15 minutes some app gave pictures of 32 MB, nearly a full 4K window, about 30 times a second. Bach copied 1 GB a second. Over 52 minutes, copying took 8 ms or longer 201 times, and 92 ms at the worst. During such a copy no screen gets a new picture.

Wayland has the answer built in. With each picture an app says which parts of it are new (`damage` and `damage_buffer`). Bach read that and threw it away.

## Options considered

- **Compare the new picture with the old one.** It needs no help from the app, but Bach would have to read all of both pictures, which is the work this is meant to save. Rejected.
- **Let Smithay keep the texture with the surface.** Its `import_shm_buffer` can load parts. It then keeps one texture for each surface until the surface goes, also for windows on a workspace nobody sees, and gives no way to drop it. It also goes on using a texture after the app changed from a picture with transparency to one without. Rejected.
- **Load the parts into the texture Bach already keeps,** with one drawing call of Bach's own. Chosen.

## Decision

1. **Bach remembers what an app says it changed.** For each surface it keeps, for the last 8 pictures, the parts that differ from the picture before. A picture has at most 16 parts. When one more comes, Bach puts the one rectangle around all it has so far in their place, and goes on from there. A part named on the surface is turned into pixels of the picture when the app commits it.
2. **A new picture is loaded into the texture of the earlier one, and only where it differs from it.** When Bach did not draw some pictures in between, it loads what changed in any of them. This holds for all screens that show the surface, whichever draws first.
3. **The whole picture is loaded into a new texture, as before, when Bach cannot be sure what changed.** That is when:
   - the surface showed nothing before, or the app gave 8 or more pictures since the one in the texture;
   - the size or the pixel format is another one;
   - the app names no part, or none inside the picture. When it names more than 16, Bach looks only at the one nearest to the picture's first corner, because it no longer has the others;
   - the app names a part on a surface that is turned, cropped or stretched. Apps that do that name parts of the picture instead;
   - the parts together are as big as the picture;
   - a closed window that is still seen fading shows the texture (ADR 0332), so it must stay as it is;
   - the graphics card refuses to load the part.

   Bach asks about the size, the format and the named parts of each picture when the app commits it, also of one that a newer picture replaces before Bach draws it. When all of that one was new, the newer one is loaded whole.
4. **What an app names without giving a picture counts for its next picture.** Bach looks at no picture again until the app gives another (ADR 0122), so it must not forget that part. The same goes for a part named after the last of several pictures that wait together.
5. **A part of a window that waits for the window keeps what changed in every picture that waited,** also in those that a newer one replaced (ADR 0123).
6. **The CPU reads an app's picture where it lies,** without a copy, as before. Pictures of the graphics card are not copied either. Nothing changes for both.
7. **The counter of ADR 0300 counts what is really copied.** A picture of which a part is loaded counts as one picture with the size of that part.

One more `unsafe` block in `backend/gpu.rs`, added to the list of ADR 0111 (rule 2): `loaded_in_part` calls `BindTexture`, `PixelStorei` and `TexSubImage2D` inside `with_context`, so the context that owns the texture is current, and `GetError` before and after them, once each, to hear whether the card took the parts. The pointer comes from Smithay's `with_buffer_contents`, which keeps the app's memory mapped during the call and catches the fault when the app makes its file shorter. Before the call Bach checks that the format is one of the two with 4 bytes for each pixel, that the rows are whole pixels apart and at least as long as the picture is wide, that the last row ends inside the memory, that the texture has the size of the picture, and that each part lies inside it. No Rust reference to the app's memory is made, because the app can write to it at any time. OpenGL has read the memory when the call returns. Every setting it changes is put back.

The test that has the card refuse a part needs one more `unsafe` block, in `loses_its_room`, which is only built for tests. It calls `BindTexture` and `TexImage2D` inside `with_context` of the renderer that made the texture, so the texture belongs to the current context. The null pointer asks for room of 1 by 1 pixel without reading any memory of Bach. From then on Smithay believes the texture to be larger than it is. The test does nothing with that texture but offer it one part, which OpenGL refuses because it lies outside; the texture is then dropped and a new one is made.

## Consequences

- An app that changes little costs little, however big its window is.
- A texture now changes after it was loaded. Bach's drawing of earlier frames is not touched, because the card carries out the work in order. Whoever keeps a texture to draw it later must know that it can show a newer picture by then. A window that closes keeps its last picture: from then on its textures are not changed any more, also when the app shows a part of it in another window.
- An app that names less than it changed shows old pixels in the rest. Such an app looks wrong in every other compositor too, because they all rely on this.
- An app that scrolls or plays a video changes most of its picture and gains little. Only drawing with the graphics card helps there (ADR 0245).
- Tests: `wayland/changed.rs` for the rules alone, one of them with random parts against a list of single pixels. `wayland/changing.rs` draws with the software driver: an app gives a picture that differs everywhere and names one part, and only that part may change on the screen and be counted. A random app that names all it changes, in a window and in a part of it that waits, must look the same as when each picture is loaded whole. `paneled.rs` for two screens, `gliding/closing.rs` for a window that closes while its app goes on drawing, or while a part of it moves on to another window. One more random test in `changed.rs` applies the same commits one by one and in random groups, and both must ask for what a count of single pixels asks for.
- Not checked: a real graphics card.

## In plain words

An app that does not use the graphics card hands Bach its picture in ordinary memory, and Bach has to copy it to the card. Until now Bach copied all of it, even when only the cursor blinked. For a big window on the 4K screen that is 32 MB each time, and the screens wait while it happens.

Apps say which part of the picture is new. Bach now listens to that and copies only this part. When an app does not say it, or Bach is not sure, it copies everything as before.
