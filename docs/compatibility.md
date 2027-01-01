# Module compatibility

[README](../README.md) · [Modules](modules.md) · **Module compatibility** · [中文](zh-CN/compatibility.md)

How many operations of the module system each module uses in its scripts, triggers, menus, dialogs, mission templates and presentations, and how many of them OpenWarband runs. An operation that is missing is skipped, and the script goes on with the next one.

<!-- written by the engine -->

| Module | Operations it uses | Run | Only recorded, not shown yet | Missing |
|---|---|---|---|---|
| Native | 750 | 720 | 30 | 0 |
| Prophesy of Pendor | 769 | 737 | 32 | 0 |
| Viking Conquest | 867 | 829 | 38 | 0 |

No operation that these modules use is missing.

<!-- end -->

To get the numbers of your own module, run this in the repository. It rewrites the table above.

```sh
cargo run --release -p openwarband-play --example coverage -- "My module" <folder of the module>
```
