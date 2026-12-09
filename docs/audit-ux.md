# Audit UX de codix — décembre 2026

Méthode : l'app réelle a été pilotée au clavier et à la souris sous un écran virtuel (Xvfb + XTest), avec un profil vierge et un dossier de test. En parallèle, Codex a fait une lecture complète du code. Chaque point indique s'il a été **reproduit** dans l'app ou **lu** seulement dans le code.

## Corrigé dans cette série

| # | Problème | Vérifié |
|---|----------|---------|
| 1 | Entrée ne validait pas « Nouveau fichier / dossier / Renommer » : le champ reprenait le focus dans la même image, donc `lost_focus()` n'était jamais vrai. | reproduit, corrigé |
| 2 | Le champ du dialogue ne prenait pas le focus quand l'arbre ou l'éditeur l'avait : les lettres tapées partaient ailleurs, puis Entrée validait un nom vide. | reproduit, corrigé |
| 3 | Après la création d'un fichier, l'éditeur ne recevait pas le focus (egui ignore les widgets sous une modale pendant une image). | reproduit, corrigé (s'applique à toutes les modales) |
| 4 | L'indication « nom, ou dossier/nom » était refusée (« sans / ni \\ »). `src/lib.rs` est maintenant accepté et crée le dossier ; `..` et les chemins absolus restent refusés. | reproduit, corrigé, testé |
| 5 | Renommer : le nom était pré-rempli sans sélection, donc taper ajoutait au nom (`b.txtc.txt`). Le nom sans l'extension est maintenant sélectionné. | reproduit, corrigé |
| 6 | Sous Linux, renommer `foo.rs` en `Foo.rs` alors que `Foo.rs` existe écrasait ce dernier. | reproduit, corrigé |
| 8 | Un fichier ouvert et non modifié, changé par un autre programme (git, formateur), est rechargé automatiquement ; le curseur reste en place. Un onglet avec des modifications garde les siennes. | testé dans l'app + test unitaire |
| 9 | Réglages / Extensions : la recherche n'avait jamais le focus. Elle l'a maintenant à l'ouverture (Ctrl+, / Ctrl+Maj+X) et avec Ctrl+F. | reproduit, corrigé |
| 10 | « Formater à l'enregistrement » précise maintenant : Ctrl+S, pas l'enregistrement automatique. | — |
| 7 | **Auto-save** (nouveau, activé par défaut, Réglages › Fichiers) : enregistre 1 s après la dernière frappe et quand la fenêtre perd le focus. Il n'écrase jamais un fichier modifié ou supprimé par un autre programme : il prévient, et Ctrl+S reste le choix explicite. | testé dans l'app + test unitaire |

## Restant — bugs (par gravité)

1. **Supprimer un fichier modifié perd les modifications** (`src/app.rs`, `Prompt::Delete`). La corbeille ne contient que la version disque. Avec l'auto-save, la fenêtre de risque n'est plus que d'une seconde. *Lu.*
2. **Conflit sur un onglet modifié** : si un autre programme change un fichier qui a aussi des modifications dans codix, l'auto-save s'arrête et prévient, mais rien ne propose « Recharger » (seul Ctrl+S, qui écrase, existe). Un rechargement efface aussi l'historique d'annulation. *Reproduit.*
3. **Prompt « Ne pas enregistrer » et auto-save** : si on ferme un onglet modifié dans la seconde qui suit la frappe, l'auto-save peut enregistrer pendant que la question est affichée. Le texte de la question devient alors faux, mais aucune donnée n'est perdue. *Lu.*
4. **Un fichier non accessible en écriture bloque l'auto-save des suivants** dans le même lot (`save_serials` s'arrête à la première erreur). *Lu.*
5. **Dossier récent supprimé** : cliquer dessus remplace l'espace de travail par un arbre vide, sans message clair (`src/welcome.rs`, `set_workspace`). *Lu.*
6. **Recherche dans le dossier** : les anciens résultats restent visibles après modification de la requête ou changement de dossier (`src/search.rs`). *Lu.*
7. **Raccourcis en double** : la page Réglages accepte qu'un raccourci soit attribué à deux commandes, mais seule la première s'exécute (`src/settings_page.rs`, `Keymap::take`). *Lu.*
8. **Terminaux** : fermer un terminal en arrière-plan change le terminal actif (index décalé, `src/terminal/mod.rs`). *Lu.*
9. **Réimport d'une extension** déjà activée : la nouvelle version est réactivée sans le demander (`src/extensions/mod.rs`). *Lu.*

## Restant — frictions

- **F2 renomme le fichier ouvert, pas la ligne sélectionnée dans l'arbre** ; il n'existe pas de touche Suppr dans l'arbre (seulement le menu contextuel).
- **Le dialogue de création ne dit pas où le fichier sera créé** : c'est le dossier sélectionné, ou le parent du fichier sélectionné. Afficher ce chemin relatif.
- **Premier lancement** : pas d'« Ouvrir un fichier » (Ctrl+O ouvre un dossier, contrairement à VS Code). La palette de commandes n'apparaît pas sur l'écran d'accueil. Les raccourcis affichés sont écrits en dur et ne suivent pas les réaffectations.
- **Terminal** : aucune commande pour revenir à l'éditeur sans masquer le panneau ; Ctrl+J est intercepté avant d'arriver au shell.
- **Aller à la ligne** se ferme sans rien faire sur une saisie invalide ; le nombre de remplacements de « Tout remplacer » ne s'affiche qu'une image.

## Accessibilité

- Les onglets et la palette sont dessinés, sans libellés pour les lecteurs d'écran. Le point « non enregistré » n'a pas d'équivalent texte.
- Thème clair : les lettres correspondantes sur la ligne sélectionnée de la palette ont un contraste de 3,66:1 (minimum 4,5:1).

## Ce qui marche bien

Écran d'accueil clair (langue et thème dès le départ), arbre utilisable au clavier, création de fichier entièrement au clavier, palette qui trouve aussi les réglages, suppression vers la corbeille, messages d'erreur dans le dialogue au lieu d'une fenêtre système.

Non testé dans l'app : dialogues système (ouvrir un dossier), lecteur d'écran, Windows et macOS, extensions.
