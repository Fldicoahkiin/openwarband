# SPDX-License-Identifier: MIT
"""Mount & Blade: Warband for Mod Organizer 2.

This file goes into `plugins/basic_games/games` of Mod Organizer. How to play with it is in `docs/plugins.md`.

A mod is laid over the folder of the game: a large module in `Modules/<name>`, a plugin of OpenWarband in
`openwarband/plugins/<id>`. Before OpenWarband starts, the order of the mods is written into a setup that belongs to
the profile. That setup, with its saved games, lies in the folder of the profile.
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Any, Callable, Iterable

from PyQt6.QtCore import QDir, QFileInfo, QLocale
from PyQt6.QtWidgets import QApplication, QInputDialog, QMessageBox

import mobase

from ..basic_features.basic_save_game_info import BasicGameSaveGame
from ..basic_game import BasicGame

WINDOW = "openwarband-window.exe"
TOOL = "openwarband.exe"
PLUGINS = "openwarband/plugins"
REMASTER = "remaster"
# What makes a folder a plugin.
SIGNS = [("plugin.lua", False), ("changes.lua", False), ("module", True), ("changes", True), (REMASTER, True)]
# Files beside a mod that say something about it. The game has no use for them.
DOCUMENTS = set("txt md pdf rtf doc docx htm html url nfo jpg jpeg png bmp gif webp".split())
# Texts that belong to a module, and so are no documents.
TABLES = set(
    "actions conversation dialog_states factions game_variables info_pages item_kinds1 map map_icons menus meshes"
    " mission_templates music particle_systems parties party_templates postfx presentations quests quick_strings"
    " scene_props scenes scripts simple_triggers skills skins sounds strings tableau_materials tag_uses triggers"
    " troops variable_uses variables".split()
)
# Folders of a module.
PARTS = set("resource textures sceneobj sounds music data languages".split())
# Folders within folders that are looked into.
DEEPEST = 12


def say(english: str, chinese: str) -> str:
    return chinese if QLocale.system().name().startswith("zh") else english


# What is in an archive, and where it goes.


class Item:
    """A file or a folder. `entry` is what Mod Organizer has for it, and `read` gives what is in a folder."""

    def __init__(self, name: str, read: Callable[[], Iterable[Item]] | None = None, entry: Any = None):
        self.name, self.entry, self.is_folder = name, entry, read is not None
        self._read, self._items = read, None

    @property
    def items(self) -> dict[str, Item]:
        if self._items is None:
            self._items = {item.name.lower(): item for item in (self._read() if self._read else ())}
        return self._items

    def has(self, name: str, folder: bool) -> bool:
        item = self.items.get(name)
        return item is not None and item.is_folder == folder


def is_game(folder: Item) -> bool:
    """Whether a folder is laid out like that of the game."""
    own = folder.items.get("openwarband")
    return folder.has("modules", True) or folder.has("commonres", True) or bool(own and own.has("plugins", True))


def is_plugin(folder: Item) -> bool:
    return any(folder.has(name, is_folder) for name, is_folder in SIGNS)


def is_table(name: str) -> bool:
    stem, _, ending = name.lower().rpartition(".")
    return ending == "txt" and stem in TABLES


def is_document(name: str) -> bool:
    return name.lower().rpartition(".")[2] in DOCUMENTS and not is_table(name)


def looks_like_a_module(folder: Item) -> bool:
    items = folder.items.items()
    return any(name in PARTS if item.is_folder else is_table(name) for name, item in items)


def is_id(name: str) -> bool:
    """Whether the engine takes this as the name of a plugin."""
    return re.fullmatch("[a-z0-9_-]+", name) is not None


class Arranged:
    """`places` has the folder that each part goes into, and `strange` what nobody can place."""

    def __init__(self) -> None:
        self.places: list[tuple[str, Item]] = []
        self.strange: list[str] = []

    @property
    def is_clear(self) -> bool:
        goals = [(folder.lower(), item.name.lower()) for folder, item in self.places]
        # Two for the same place are for the player to choose from.
        return bool(goals) and not self.strange and len(set(goals)) == len(goals)


def arrange(root: Item, modules: Callable[[], Iterable[str]]) -> Arranged:
    """Finds a place for all parts of an archive. `modules` gives the names of the modules that are there already."""
    done = Arranged()
    known: set[str] | None = None

    def lay_out(folder: Item) -> None:
        for item in folder.items.values():
            if item.is_folder and item.name.lower() == "modules":
                done.places += [("Modules", part) for part in item.items.values()]
            elif item.is_folder and item.name.lower() == "openwarband":
                for part in item.items.values():
                    if part.is_folder and part.name.lower() == "plugins":
                        done.places += [(PLUGINS, plugin) for plugin in part.items.values()]
                    else:
                        done.places.append(("openwarband", part))
            else:
                done.places.append(("", item))

    def look(folder: Item, path: str, depth: int) -> None:
        nonlocal known
        # The archive itself has no name that anything could be called by.
        is_root = depth == 0
        if is_game(folder):
            return lay_out(folder)
        if folder.has("module.ini", False):
            return done.strange.append("module.ini") if is_root else done.places.append(("Modules", folder))
        if is_plugin(folder):
            if not is_root:
                fits = is_id(folder.name)
                return done.places.append((PLUGINS, folder)) if fits else done.strange.append(path)
            if folder.has(REMASTER, True) and not any(folder.has(*sign) for sign in SIGNS[:-1]):
                done.places += [(f"{PLUGINS}/{REMASTER}", item) for item in folder.items.values()]
                return
            return done.strange.append(next(name for name, is_folder in SIGNS if folder.has(name, is_folder)))
        if not is_root and looks_like_a_module(folder):
            if known is None:
                known = {name.lower() for name in modules()}
            if folder.name.lower() in known:
                return done.places.append(("Modules", folder))
        for item in folder.items.values():
            inner = f"{path}/{item.name}" if path else item.name
            if not item.is_folder:
                if not is_document(item.name):
                    done.strange.append(inner)
            elif depth < DEEPEST:
                look(item, inner, depth + 1)
            else:
                done.strange.append(inner)

    look(root, "", 0)
    return done


# What the player has switched on.


def folders(place: Path) -> list[str]:
    try:
        return sorted(item.name for item in os.scandir(place) if item.is_dir())
    except OSError:
        return []


def find_modules(game: Path, mods: list[Path]) -> tuple[list[str], str]:
    """The modules that a game sees with these mods over it, and the one that the last of them brings."""
    found: dict[str, str] = {}
    last = "Native"
    for place in [game, *mods]:
        for name in folders(place / "Modules"):
            if (place / "Modules" / name / "module.ini").is_file():
                name = found.setdefault(name.lower(), name)
                last = last if place is game else name
    return sorted(found.values(), key=str.lower), last


def plugin_order(mods: list[Path]) -> list[str]:
    """The plugins of these mods, from the first to the last. If several mods bring parts of one, the last counts."""
    order: list[str] = []
    for mod in mods:
        for name in folders(mod / PLUGINS):
            if name in order:
                order.remove(name)
            order.append(name)
    return order


def setup_name(profile: str) -> str:
    """The setup of a profile, by a name that the engine takes."""
    name = re.sub(r'[\x00-\x1f\x7f<>:"/\\|?*]', "_", profile)
    # The engine takes at most 100 bytes.
    name = name.encode()[:90].decode(errors="ignore")
    return f"MO2 {name}".rstrip(" .")


def write(path: Path, text: str) -> None:
    """Writes a file that is whole or not there."""
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    part.write_text(text, encoding="utf-8", newline="\n")
    os.replace(part, path)


class Setups:
    """What belongs to a profile, in a folder of its own within that of the profile."""

    def __init__(self, profile_folder: Path, profile: str):
        self.folder = profile_folder / "openwarband"
        self.name = setup_name(profile)

    @property
    def module(self) -> str:
        """The module that was played last."""
        try:
            return (self.folder / "module.txt").read_text(encoding="utf-8").strip()
        except (OSError, UnicodeError):
            return ""

    def of(self, module: str) -> Path:
        return self.folder / "setups" / module / self.name

    def prepare(self, module: str, order: list[str]) -> None:
        """Gets the setup of a module ready for the start."""
        own = self.of(module)
        if not own.exists():
            # A profile that has got another name, or is the copy of another one, brings the setup along.
            before = [name for name in folders(own.parent) if name.startswith("MO2 ")]
            if len(before) == 1:
                os.rename(own.parent / before[0], own)
        lines = ["Mod Organizer writes this file before each start.", "Mod Organizer 每次启动前重写这个文件。"]
        write(own / "plugins.txt", "".join([f"# {line}\n" for line in lines] + [f"+ {id}\n" for id in order]))
        write(self.folder / "module.txt", module + "\n")

    def arguments(self, game: Path, module: str) -> list[str]:
        """What the engine is told, by its window and on the command line."""
        given = {
            "game": game,
            "module": module,
            "plugins": game / PLUGINS,
            "setups": self.folder / "setups",
            "setup": self.name,
        }
        return [text for name, value in given.items() for text in (f"--{name}", str(value))]


def save_title(first_line: str) -> str:
    """What a saved game is called, by the first line of its file."""
    try:
        about = json.loads(first_line)
        title, day = str(about["title"]), int(float(about["hours"]) // 24) + 1
    except (ValueError, KeyError, TypeError, OverflowError):
        return ""
    return say(f"{title}, day {day}", f"{title}，第 {day} 天")


# What Mod Organizer asks.


class WarbandModDataChecker(mobase.ModDataChecker):
    def __init__(self, modules: Callable[[], Iterable[str]]):
        super().__init__()
        self._modules = modules

    def _root(self, tree: mobase.IFileTree) -> Item:
        def item(entry: mobase.FileTreeEntry) -> Item:
            read = (lambda: map(item, entry)) if entry.isDir() else None
            return Item(entry.name(), read, entry)

        return Item("", lambda: map(item, tree))

    def dataLooksValid(self, filetree: mobase.IFileTree) -> mobase.ModDataChecker.CheckReturn:
        root = self._root(filetree)
        if is_game(root):
            return mobase.ModDataChecker.VALID
        if arrange(root, self._modules).is_clear:
            return mobase.ModDataChecker.FIXABLE
        return mobase.ModDataChecker.INVALID

    def fix(self, filetree: mobase.IFileTree) -> mobase.IFileTree:
        parts = [(folder, item.entry) for folder, item in arrange(self._root(filetree), self._modules).places]
        for _, entry in parts:
            entry.detach()
        filetree.clear()
        for folder, entry in parts:
            goal = filetree.addDirectory(folder) if folder else filetree
            goal.insert(entry, mobase.IFileTree.MERGE)
        return filetree


class WarbandSaveGame(BasicGameSaveGame):
    def getName(self) -> str:
        try:
            with open(self._filepath, "rb") as file:
                line = file.readline(4096).decode(errors="replace")
        except OSError:
            line = ""
        return save_title(line) or self._filepath.stem


class WarbandGame(BasicGame):
    Name = "Mount & Blade: Warband Support Plugin"
    Author = "OpenWarband"
    Version = "0.1.0"
    Description = "Large modules and plugins of Mount & Blade: Warband, for OpenWarband, the original and WSE2"

    GameName = "Mount & Blade: Warband"
    GameShortName = "mbwarband"
    GameNexusName = "mbwarband"
    GameNexusId = 191
    GameSteamId = 48700
    GameBinary = "mb_warband.exe"
    # Mods are laid over the folder of the game itself.
    GameDataPath = ""
    GameDocumentsDirectory = "%DOCUMENTS%/Mount&Blade Warband"
    GameSaveExtension = "save"
    GameSupportURL = "https://github.com/Fldicoahkiin/openwarband/blob/main/docs/plugins.md#mod-organizer"

    def init(self, organizer: mobase.IOrganizer) -> bool:
        super().init(organizer)
        self._register_feature(WarbandModDataChecker(self._known_modules))
        organizer.onAboutToRun(self._about_to_run)
        organizer.onPluginSettingChanged(self._setting_changed)
        return True

    def settings(self) -> list[mobase.PluginSetting]:
        place = say(
            f"The folder of OpenWarband, with {WINDOW} in it. Not needed if that is the folder of the game.",
            f"OpenWarband 的文件夹，里面有 {WINDOW}。就在游戏文件夹里时不用填。",
        )
        ask = say("Ask at each start which module to play.", "每次启动时问玩哪个模组。")
        return [mobase.PluginSetting("openwarband", place, ""), mobase.PluginSetting("ask", ask, True)]

    def executables(self) -> list[mobase.ExecutableInfo]:
        game = Path(self.gameDirectory().absolutePath())
        found = []
        if window := self._program(WINDOW):
            info = mobase.ExecutableInfo("OpenWarband", QFileInfo(str(window)))
            info = info.withArgument(f'--arguments "{self._start_file()}"')
            found.append(info.withWorkingDirectory(QDir(str(window.parent))))
        if tool := self._program(TOOL):
            shell = os.environ.get("COMSPEC", r"C:\Windows\System32\cmd.exe")
            line = f'/k ""{tool}" layers --arguments "{self._start_file()}" conflicts"'
            info = mobase.ExecutableInfo(say("OpenWarband: conflicts", "OpenWarband：插件冲突"), QFileInfo(shell))
            found.append(info.withArgument(line).withWorkingDirectory(QDir(str(tool.parent))))
        others = [
            ("Mount & Blade: Warband", "mb_warband.exe"),
            ("WSE2", "mb_warband_wse2_x64.exe"),
            ("WSE2 (32 bit)", "mb_warband_wse2.exe"),
        ]
        return found + [
            mobase.ExecutableInfo(title, QFileInfo(str(game / name))) for title, name in others if (game / name).is_file()
        ]

    def savesDirectory(self) -> QDir:
        setups = self._setups()
        if setups is None:
            return super().savesDirectory()
        module = setups.module
        return QDir(str(setups.of(module) / "saves" if module else setups.folder / "setups"))

    def listSaves(self, folder: QDir) -> list[mobase.ISaveGame]:
        return [WarbandSaveGame(path) for path in Path(folder.absolutePath()).glob("**/*.save")]

    def _known_modules(self) -> list[str]:
        """The names of all modules, whether they are switched on or not."""
        mods = Path(self._organizer.modsPath())
        game = Path(self.gameDirectory().absolutePath())
        return find_modules(game, [mods / name for name in folders(mods)])[0]

    def _program(self, name: str) -> Path | None:
        organizer = getattr(self, "_organizer", None)
        if organizer is None:
            return None
        given = str(organizer.pluginSetting(self.name(), "openwarband") or "").strip().strip('"')
        game = Path(self.gameDirectory().absolutePath())
        places = [Path(given), Path(given).parent] if given else [game, game / "openwarband"]
        return next((place / name for place in places if (place / name).is_file()), None)

    def _start_file(self) -> Path:
        """Programs keep the arguments that they have in the list, so all that changes stands in this file."""
        return Path(self._organizer.basePath()) / "openwarband" / "start.txt"

    def _setups(self) -> Setups | None:
        organizer = getattr(self, "_organizer", None)
        if organizer is None or not organizer.profilePath():
            return None
        return Setups(Path(organizer.profilePath()), organizer.profileName())

    def _mods(self) -> list[Path]:
        """The folders of all mods that are switched on, and behind them the one for files that programs have made."""
        mods = self._organizer.modList()
        on = [name for name in mods.allModsByProfilePriority() if mods.state(name) & mobase.ModState.ACTIVE]
        found = [mods.getMod(name) for name in on]
        return [Path(mod.absolutePath()) for mod in found if mod] + [Path(self._organizer.overwritePath())]

    def _choose(self, names: list[str], usual: str, asks: bool) -> str | None:
        """The module to play. None if the player does not want to play after all."""
        if not names:
            raise OSError(say("there is no module with a module.ini", "没有找到带 module.ini 的模组"))
        usual = next((name for name in names if name.lower() == usual.lower()), names[0])
        if len(names) == 1 or not asks:
            return usual
        words = say("Which module do you want to play?", "玩哪个模组？")
        window = QApplication.activeWindow()
        name, agreed = QInputDialog.getItem(window, "OpenWarband", words, names, names.index(usual), False)
        return name if agreed else None

    def _about_to_run(self, program: str, _folder: QDir, arguments: str) -> bool:
        plays = Path(program.replace("\\", "/")).name.lower() == WINDOW
        reads = self._start_file().as_posix().lower() in arguments.replace("\\", "/").lower()
        setups = self._setups()
        if not self.isActive() or not (plays or reads) or setups is None:
            return True
        try:
            game, mods = Path(self.gameDirectory().absolutePath()), self._mods()
            names, newest = find_modules(game, mods)
            asks = plays and bool(self._organizer.pluginSetting(self.name(), "ask"))
            module = self._choose(names, setups.module or newest, asks)
            if module is None:
                return False
            setups.prepare(module, plugin_order(mods))
            write(self._start_file(), "".join(line + "\n" for line in setups.arguments(game, module)))
        except OSError as error:
            QMessageBox.critical(QApplication.activeWindow(), "OpenWarband", str(error))
            return False
        return True

    def _setting_changed(self, plugin: str, key: str, _old: mobase.MoVariant, _new: mobase.MoVariant) -> None:
        if plugin != self.name() or key != "openwarband":
            return
        if self._program(WINDOW):
            words = say(
                "OpenWarband is there. Restart Mod Organizer, and it is in the list of programs. If it was there"
                " before, open <Edit...> in that list and press Reset.",
                "找到 OpenWarband 了。重启 Mod Organizer，它就在程序列表里。以前已经有的话，在列表里打开 <编辑...>，按“重置”。",
            )
            QMessageBox.information(QApplication.activeWindow(), "OpenWarband", words)
        else:
            words = say(f"There is no {WINDOW} in this folder.", f"这个文件夹里没有 {WINDOW}。")
            QMessageBox.warning(QApplication.activeWindow(), "OpenWarband", words)
