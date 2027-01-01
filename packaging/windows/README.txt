FluxTuber for Windows (test build)
==================================

This build has not been tried on Windows by its author yet. Expect rough edges.

1. Unpack the whole folder anywhere, for example into Documents.
2. Start fluxtuber-studio.exe. It starts fluxtuber.exe (the server) by itself.
3. In OBS add a Browser source with the address http://127.0.0.1:7878/overlay.

Settings and avatars live in %LOCALAPPDATA%\FluxTuber; the window's own choices in
%APPDATA%\FluxTuber\studio.json. Closing the window does not stop the overlay:
fluxtuber.exe keeps running until you stop it in the Task Manager.

Not there yet on Windows: keys that work while another program is in front, gamepads and
MIDI controllers, the program's own camera tracking, following the mouse, and file choosers
(type the path into the field instead).

---

FluxTuber для Windows (пробна збірка)

Автор ще не пробував цю збірку на Windows, тож можливі негаразди.

1. Розпакуйте всю теку куди завгодно, наприклад у «Документи».
2. Запустіть fluxtuber-studio.exe. Воно саме запустить fluxtuber.exe (сервер).
3. В OBS додайте джерело «Браузер» з адресою http://127.0.0.1:7878/overlay.

Налаштування й аватари лежать у %LOCALAPPDATA%\FluxTuber, власні вибори вікна в
%APPDATA%\FluxTuber\studio.json. Закрите вікно не зупиняє оверлей: fluxtuber.exe працює, доки
ви не зупините його в Диспетчері завдань.

Чого на Windows ще немає: клавіш, що працюють, коли попереду інша програма, геймпадів і
MIDI-контролерів, власного стеження камерою, руху за мишею та вікон вибору файлу (шлях можна
вписати в поле).
