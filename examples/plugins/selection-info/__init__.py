"""Log the number of atoms and the elements in the current selection."""

from collections import Counter


def register(app):
    def show(ctx, args):
        if not (app.has("structure/get") and app.has("selection/get")):
            app.log("Structure and selection API is unavailable")
            return
        structure = app.structure()
        if structure is None:
            app.log("No structure loaded")
            return
        selected = set(app.selection())
        elements = Counter(
            element for atom_id, element in zip(
                structure.atoms["id"], structure.atoms["element"]
            ) if atom_id in selected
        )
        summary = ", ".join("%s: %d" % item for item in sorted(elements.items()))
        app.log("Atoms: %d; selected: %d%s" % (
            len(structure.atoms["id"]), len(selected),
            "; " + summary if summary else "",
        ))

    app.add_command("plugin.selection-info.show", show)
    app.add_menu_item("menu/view", 510, "Selection info", "plugin.selection-info.show")
