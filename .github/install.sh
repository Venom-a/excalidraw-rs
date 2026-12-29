set -e
hdiutil attach -nobrowse -mountpoint /tmp/image old/*.dmg
ditto "/tmp/image/Excalidraw RS.app" "/Applications/Excalidraw RS.app"
hdiutil detach /tmp/image
