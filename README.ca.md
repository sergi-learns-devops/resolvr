# Resolvr

**[Español](README.md)** | Català | [English](README.en.md)

Aplicació per a Windows, escrita en Rust, per consultar i canviar fàcilment els servidors DNS (primari i secundari) dels teus adaptadors de xarxa. Inclou interfície gràfica i línia d'ordres en un únic executable.

<p align="center">
  <img src="docs/screenshot.png" alt="Interfície gràfica de Resolvr">
</p>

## Característiques

- Mostra la configuració DNS actual de cada adaptador (manual o automàtica per DHCP).
- Permet introduir DNS propis o fer servir perfils ràpids: Cloudflare, Google i Quad9.
- Restaura els DNS per defecte (automàtics/DHCP).
- Llista tots els adaptadors de l'equip (Wi-Fi, Ethernet, virtuals…).
- Interfície gràfica amb tema clar/fosc que segueix el de Windows.

## Descarregar

Descarrega l'últim executable des de [Releases](https://github.com/sergi-learns-devops/resolvr/releases) (`resolvr-windows-x64.zip`), descomprimeix-lo i executa `resolvr.exe`. No requereix instal·lació.

> Com que no està signat, Windows SmartScreen pot avisar d'un editor desconegut: tria "Més informació" → "Executa de totes maneres".

## Requisits

- Windows 10 o 11.
- [Rust](https://www.rust-lang.org/tools/install) per compilar.
- **Permisos d'administrador** per canviar els DNS. Consultar no els necessita.

## Compilar

```powershell
cargo build --release
```

L'executable queda a `target\release\resolvr.exe`.

## Ús

### Interfície gràfica

Executa `resolvr.exe` sense arguments. Tria l'adaptador, escriu els DNS (o prem un perfil) i prem **Aplicar DNS**. Si no has obert l'aplicació com a administrador, fes servir el botó **Reiniciar como administrador**.

### Terminal

Obre PowerShell **com a administrador** per als comandaments que modifiquen la configuració.

| Ordre | Descripció |
|---|---|
| `resolvr show` | Mostra els DNS dels adaptadors físics actius |
| `resolvr show --all` | Inclou adaptadors virtuals i desconnectats |
| `resolvr adapters` | Llista tots els adaptadors amb estat, tipus, mode i DNS |
| `resolvr profiles` | Llista els perfils predefinits |
| `resolvr set <perfil>` | Aplica un perfil: `cloudflare`, `google` o `quad9` |
| `resolvr set <primari> [secundari]` | Aplica DNS manuals (IPv4) |
| `resolvr reset` | Restaura els DNS automàtics (DHCP) |

Tots els comandaments que canvien la configuració accepten `-i`/`--adapter` per triar un adaptador concret, per nom o per índex d'interfície. Si hi ha dos adaptadors amb el mateix nom, el nom es rebutja i cal fer servir l'índex. Sense `-i`, actuen sobre tots els adaptadors físics actius.

### Exemples

```powershell
resolvr show
resolvr set cloudflare
resolvr set 1.1.1.1 1.0.0.1 -i "Wi-Fi"
resolvr reset -i "Ethernet"
```

## Perfils

| Perfil | Primari | Secundari |
|---|---|---|
| cloudflare | 1.1.1.1 | 1.0.0.1 |
| google | 8.8.8.8 | 8.8.4.4 |
| quad9 | 9.9.9.9 | 149.112.112.112 |

## Notes

- Només es gestionen DNS IPv4. `reset` torna l'adaptador a automàtic, cosa que també esborra els DNS IPv6 manuals que tingués.
- Es rebutgen adreces no vàlides com a DNS (`0.0.0.0`, broadcast, multicast, reservades i link-local `169.254.0.0/16`) i que el secundari sigui igual al primari. El loopback (`127.0.0.1`) s'accepta a propòsit, per a un resolutor local.
- L'idioma de la interfície segueix el de Windows: espanyol si Windows està en espanyol i anglès per a qualsevol altre idioma. Es pot forçar amb la variable d'entorn `RESOLVR_LANG=es` o `RESOLVR_LANG=en`.
- Internament fa servir PowerShell del sistema (ruta absoluta de System32).

## Tests

```powershell
cargo test
```

## Llicència

MIT. Consulta [LICENSE](LICENSE).
