#!/usr/bin/env python3
import json,os,sys
skin=sys.argv[1]
p=os.path.join(skin,'Plugin Skins','TUI.json')
s=open(p).read()
s=s.replace(',\n                "/usr/share/Akai/Content/Synths/Generic/Generic Menu Overlay.json"','')
assert 'Generic Menu Overlay' not in s
json.loads(s); open(p,'w').write(s)
print('skin_post: Generic Menu Overlay import removed')
