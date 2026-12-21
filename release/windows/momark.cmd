@rem Starts momark from cmd or PowerShell. --launcher lets momark.exe start its window in the background,
@rem so the command returns instead of waiting for momark to exit.
@"%~dp0..\momark.exe" --launcher %*
