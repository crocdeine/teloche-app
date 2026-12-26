// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#import <Foundation/Foundation.h>

/// Petite capture de l'image en cours (`lecteur` : un VLCMediaPlayer). Rattrape l'exception
/// Objective-C que VLCKit lève quand la capture échoue (Swift ne le peut pas) : renvoie NO.
BOOL TelocheCaptureSure(id _Nonnull lecteur, NSString * _Nonnull chemin, int largeur, int hauteur);
