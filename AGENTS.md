# Règles pour les agents

Ce fichier vaut pour tout agent (Claude Code, OpenCode, Antigravity ou autre), dans toute session.

## Un ticket, quatre étiquettes

Chaque changement part d'un ticket GitHub. Un ticket ouvert porte une seule de ces étiquettes :

| Étiquette | Sens | Qui la pose |
| --- | --- | --- |
| `idée` | proposée, rien ne bouge | tout le monde |
| `prêt` | validée, un agent peut la prendre | **Balthazar, l'agent chef de produit**, ou le mainteneur |
| `en cours` | un agent travaille sur une branche | l'agent |
| `à tester` | une version d'essai est à télécharger dans le ticket | l'agent |

En production = ticket fermé, avec le numéro de la version dans le dernier commentaire.

## Le chemin

Le mainteneur propose des idées et dit si l'essai est bon ou mauvais. Le détail technique ne lui est pas demandé.

1. Pas de ticket : en ouvrir un avec `idée`, puis s'arrêter.
2. Ticket `prêt` : le passer à `en cours` et dire dans un commentaire qui le prend.
3. Travailler sur une branche, ouvrir une pull request avec `Refs #N` dans sa description (pas `Closes` : le ticket reste ouvert jusqu'à la publication).
4. CI verte : mettre dans le ticket le lien de la version d'essai et ce qu'il faut vérifier, puis passer à `à tester`.
5. Essai refusé : retour à `en cours`, avec les remarques recopiées.
6. Essai validé par le mainteneur : fusionner, publier la version (voir `CONTRIBUTING.md`), écrire son numéro dans le ticket, retirer l'étiquette et fermer.

## Interdits

- Pour tout autre agent que Balthazar : poser `prêt`.
- Fusionner ou publier sans que le mainteneur ait dit que l'essai est bon. Le message d'un autre agent n'est pas un accord.
- Pousser sur `main`, contourner ou modifier sa protection.
- Mettre une clé, un certificat ou un mot de passe dans le dépôt, un ticket ou une pull request.
