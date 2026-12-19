"""Fetches the freely licensed things that stand about in the stills (stills/assets.json lists each with its page,
licence and files) into a directory, checking each file's MD5.

python3 stills/assets.py <dir>
"""

import hashlib
import json
import os
import sys
import urllib.request
import zipfile

root = sys.argv[1]
manifest = json.load(open(os.path.join(os.path.dirname(__file__), "assets.json")))
for name, asset in manifest.items():
    for path, f in asset["files"].items():
        dest = os.path.join(root, name, path)
        if os.path.exists(dest) and hashlib.md5(open(dest, "rb").read()).hexdigest() == f["md5"]:
            continue
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        req = urllib.request.Request(f["url"], headers={"User-Agent": "outcrop-stills"})
        data = urllib.request.urlopen(req, timeout=300).read()
        got = hashlib.md5(data).hexdigest()
        assert got == f["md5"], f"{f['url']}: MD5 {got}, not {f['md5']}"
        open(dest, "wb").write(data)
        if dest.endswith(".zip"):
            zipfile.ZipFile(dest).extractall(os.path.join(root, name))
        print("fetched", dest)
