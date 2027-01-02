FluxTuber for Windows (test build)
==================================

This build has run in Wine on Linux, but not yet on a real Windows. Expect rough edges.

1. Unpack the whole folder anywhere, for example into Documents.
2. Start fluxtuber-studio.exe. It starts fluxtuber.exe (the server) by itself.
3. On the «OBS» page of the window, copy the address for OBS and add it in OBS as a Browser
   source.

Settings and avatars live in %LOCALAPPDATA%\FluxTuber; the window's own choices in
%APPDATA%\FluxTuber\studio.json. Closing the window does not stop the overlay:
fluxtuber.exe keeps running until you stop it in the Task Manager.

Not there yet on Windows: gamepads and MIDI controllers, the program's own camera tracking,
following the mouse, and starting with Windows. Keys that work while another program is in
front and the file choosers are written for Windows but have not been tried there.

---

FluxTuber для Windows (пробна збірка)

Ця збірка вже працювала у Wine на Linux, але на справжній Windows її ще не пробували, тож
можливі негаразди.

1. Розпакуйте всю теку куди завгодно, наприклад у «Документи».
2. Запустіть fluxtuber-studio.exe. Воно саме запустить fluxtuber.exe (сервер).
3. На сторінці «OBS» у вікні скопіюйте адресу для OBS і додайте її в OBS як джерело «Браузер».

Налаштування й аватари лежать у %LOCALAPPDATA%\FluxTuber, власні вибори вікна в
%APPDATA%\FluxTuber\studio.json. Закрите вікно не зупиняє оверлей: fluxtuber.exe працює, доки
ви не зупините його в Диспетчері завдань.

Чого на Windows ще немає: геймпадів і MIDI-контролерів, власного стеження камерою, руху за
мишею та запуску разом із Windows. Клавіші, що працюють, коли попереду інша програма, і вікна
вибору файлу написано для Windows, але там їх ще не пробували.
