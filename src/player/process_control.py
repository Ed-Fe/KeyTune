"""Controle de processos externos de longa duração (yt-dlp, FFmpeg).

Usado pelo download e pela conversão para cancelar, de outra thread, um
processo que já está rodando.
"""

from __future__ import annotations

import subprocess
import sys
import threading


def terminate_process_tree(process) -> None:
    if process.poll() is not None:
        return
    try:
        if sys.platform.startswith("win"):
            # O yt-dlp.exe empacotado lança um processo filho (e o FFmpeg,
            # outro): terminate() sozinho deixaria os dois órfãos.
            subprocess.run(
                ["taskkill", "/PID", str(process.pid), "/T", "/F"],
                check=False,
                capture_output=True,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )
        else:
            process.kill()
    except OSError:
        pass


class CancelToken:
    """Permite cancelar, de outra thread, uma tarefa que já está rodando."""

    def __init__(self):
        self._event = threading.Event()
        self._lock = threading.Lock()
        # Mais de um quando a tarefa roda processos em paralelo.
        self._processes: list[subprocess.Popen] = []

    @property
    def cancelled(self):
        return self._event.is_set()

    @property
    def event(self):
        return self._event

    def attach(self, process):
        with self._lock:
            self._processes = [running for running in self._processes if running.poll() is None]
            self._processes.append(process)
        if self._event.is_set():
            terminate_process_tree(process)

    def cancel(self):
        self._event.set()
        with self._lock:
            processes = list(self._processes)
        for process in processes:
            terminate_process_tree(process)


def run_cancellable(command, *, timeout, cancel_token=None, **popen_kwargs) -> subprocess.CompletedProcess:
    """Como ``subprocess.run(command, capture_output=True, timeout=timeout)``, mas cancelável.

    O processo fica preso ao *cancel_token*: cancelar o mata na hora, em vez de
    esperar o fim dele, e quem chamou vê um código de saída diferente de zero.
    Levanta ``OSError`` se não der para iniciar e ``subprocess.TimeoutExpired``
    (já com o processo morto) se passar de *timeout* segundos.
    """
    popen_kwargs.setdefault("creationflags", getattr(subprocess, "CREATE_NO_WINDOW", 0))
    process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, **popen_kwargs)
    try:
        if cancel_token is not None:
            cancel_token.attach(process)
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            terminate_process_tree(process)
            process.communicate()
            raise
    finally:
        # Nada fica rodando para trás, nem se a espera for interrompida.
        if process.poll() is None:
            terminate_process_tree(process)
            process.wait()
    return subprocess.CompletedProcess(command, process.returncode, stdout, stderr)
