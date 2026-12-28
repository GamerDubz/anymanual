---
name: anymanual
description: Turn a 3D model made of several parts (3MF, GLB, glTF, OBJ, STL) into an illustrated building manual with parts list, cut list and a drawing for each step. Use for assembly instructions, exploded steps, finding the order in which parts go together, or checking that parts of an assembly do not collide.
---

# anymanual

Use the MCP tools `plan`, `make` and `spec`, or the program itself (`anymanual MODEL -o manual.pdf`). If it is missing: `cargo install anymanual`, or a download from https://github.com/GamerDubz/anymanual/releases.

1. The parts must be separate objects with good names. Export an assembly as 3MF, GLB or OBJ, not as one merged mesh.
2. Run `anymanual check MODEL` first. Parts that run into each other have no way in; fix the model rather than the manual.
3. Make the plan (`-o plan.json`, or the tool `plan`) and read `steps`. `by_hand: true` means that no way in was found. `stands: false` means that somebody has to hold it. `shut_off_by` names the step after which a part can no longer be reached: say so when it needs service, such as a battery.
4. Look at the picture of each such step, and of the last one. Does a person have room for it? Is the order sensible?
5. Where the file does not say how a part moves, or the order is wrong, write a rules file: `joints` for hinges and slides, `before` for the order, `together` for parts that are built apart. `anymanual spec` has the form. Do not rename or move parts to get another order.
6. Make the manual, and look at its pages before you hand it over. Say which steps are still marked "by hand".

`rules_not_kept` in the plan lists rules that no order can keep: tell the user, do not drop them silently.
