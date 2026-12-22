from run85 import source, PANEL, TARGETS
from pathlib import Path
from shutil import copyfile

folder = Path("tmp/85/models")
folder.mkdir(parents=True, exist_ok=True)
for n in PANEL:
    path = folder / f"{n}.mps"
    if n not in TARGETS:
        with source(n) as p:
            print(p)
    else:
        with source(n) as p:
            copyfile(p, path)
        print(path)
