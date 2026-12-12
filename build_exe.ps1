# Buduje dist\Warstwa Music Deck.exe (uruchom z folderu warstwa_deck)
.venv\Scripts\python.exe -m PyInstaller --noconfirm --onefile --noconsole --name "Warstwa Music Deck" `
  --icon "$PWD\app\icon.ico" --paths app --hidden-import pystray._win32 `
  --collect-submodules winsdk.windows.media.control --collect-submodules winsdk.windows.storage.streams `
  --distpath dist --workpath build --specpath build app\warstwa_deck.py
