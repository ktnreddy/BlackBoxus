#!/usr/bin/env python3
"""Makes password-rules.txt from quirks/password-rules.json of
https://github.com/apple/password-manager-resources, given as the argument."""

import json
import pathlib
import sys

sites = json.loads(pathlib.Path(sys.argv[1]).read_text())
lines = [
    host + "\t" + site["password-rules"].strip()
    for host, site in sorted(sites.items())
]
out = pathlib.Path(__file__).with_name("password-rules.txt")
out.write_text("\n".join(lines) + "\n")
