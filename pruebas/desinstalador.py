#!/usr/bin/env python3
"""Pruebas de desinstalar.sh en una carpeta de usuario inventada: Docker, la contraseña y el sistema
son dobles que solo anotan lo que se les pidió. Nunca toca la instalación real."""
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]

DOBLE = '''#!/usr/bin/env python3
import json, os, pathlib, sys
nombre = pathlib.Path(sys.argv[0]).name
args = sys.argv[1:]
if nombre == 'id':
    print('1000'); sys.exit(0)
with open(os.environ['MOCK_LOG'], 'a') as log:
    log.write(json.dumps([nombre, *args]) + '\\n')
if nombre in ('pkexec', 'sudo') and os.environ.get('MOCK_CANCELAR') == '1':
    sys.exit(126)
'''


class Desinstalador(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='zykro desinstalar ')
        self.addCleanup(self.tmp.cleanup)
        base = Path(self.tmp.name)
        dobles = base / 'bin'
        dobles.mkdir()
        doble = base / 'doble'
        doble.write_text(DOBLE)
        doble.chmod(0o755)
        for nombre in ['id', 'pkexec', 'sudo', 'docker', 'notify-send', 'update-desktop-database', 'kbuildsycoca6']:
            (dobles / nombre).symlink_to(doble)
        self.casa = base / 'usuario'
        self.log = base / 'ordenes.jsonl'
        # Entorno mínimo: ninguna variable XDG del equipo real.
        self.env = {'HOME': str(self.casa), 'PATH': f'{dobles}:/usr/bin:/bin', 'MOCK_LOG': str(self.log)}
        self.programa = [self.casa / p for p in [
            '.local/bin/zykro', '.local/bin/teclado-android', '.local/lib/zykro/teclado-fisico',
            '.local/share/applications/zykro.desktop', '.local/share/applications/zykro-app-com.juego.desktop',
            '.local/share/icons/hicolor/scalable/apps/zykro.svg', '.local/share/zykro/zykro-inicio.apk',
            '.cache/zykro/registro.log']]
        self.datos = [self.casa / '.config/zykro/config.json']
        self.ajeno = [self.casa / p for p in [
            '.local/bin/otro', '.local/share/applications/otro.desktop', '.config/otro/a', 'Imágenes/ZYKRO/foto.png']]
        for archivo in self.programa + self.datos + self.ajeno:
            archivo.parent.mkdir(parents=True, exist_ok=True)
            archivo.write_text('x')

    def correr(self, *opciones, entrada='', **env):
        return subprocess.run(['sh', str(RAIZ / 'desinstalar.sh'), *opciones], env=dict(self.env, **env),
                              input=entrada, text=True, capture_output=True)

    def ordenes(self):
        return [json.loads(l) for l in self.log.read_text().splitlines()] if self.log.exists() else []

    def quedan(self, archivos):
        return [a for a in archivos if a.exists()]

    def test_quita_el_programa_y_conserva_los_datos(self):
        p = self.correr('--si')
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertEqual(self.quedan(self.programa), [])
        self.assertEqual(self.quedan(self.datos + self.ajeno), self.datos + self.ajeno)
        self.assertNotIn(['docker', 'volume', 'rm', 'zykro-android13-datos'], self.ordenes())
        self.assertIn(['docker', 'rm', '-f', 'zykro-android'], self.ordenes())

    def test_borrar_datos_borra_ajustes_y_android(self):
        p = self.correr('--si', '--borrar-datos')
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertEqual(self.quedan(self.programa + self.datos), [])
        self.assertEqual(self.quedan(self.ajeno), self.ajeno)
        self.assertIn(['docker', 'volume', 'rm', 'zykro-android13-datos'], self.ordenes())

    def test_sin_contrasena_no_se_borra_nada(self):
        p = self.correr('--si', '--borrar-datos', MOCK_CANCELAR='1')
        self.assertEqual(p.returncode, 3, p.stdout + p.stderr)
        todo = self.programa + self.datos + self.ajeno
        self.assertEqual(self.quedan(todo), todo)
        self.assertFalse(any(o[0] == 'docker' for o in self.ordenes()))

    def test_a_mano_pide_confirmacion(self):
        p = self.correr(entrada='no\n')
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertEqual(self.quedan(self.programa), self.programa)
        self.assertEqual(self.ordenes(), [])

    def test_sin_carpeta_de_usuario_no_toca_nada(self):
        for casa in ['', '/', 'relativa']:
            p = self.correr('--si', HOME=casa)
            self.assertNotEqual(p.returncode, 0, casa)
        self.assertEqual(self.ordenes(), [])

    def test_lo_del_sistema_son_rutas_fijas(self):
        self.correr('--si')
        orden = next(o for o in self.ordenes() if o[0] == 'pkexec')
        self.assertNotIn('$', orden[-1])
        self.assertIn('/etc/udev/rules.d/70-zykro-gpu.rules', orden[-1])


if __name__ == '__main__':
    unittest.main(verbosity=2)
