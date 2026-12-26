// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#import <TargetConditionals.h>
#if TARGET_OS_IOS
#import <MobileVLCKit/MobileVLCKit.h>
#else
#import <VLCKit/VLCKit.h>
#endif

BOOL TelocheCaptureSure(id lecteur, NSString *chemin, int largeur, int hauteur) {
    @try {
        [(VLCMediaPlayer *)lecteur saveVideoSnapshotAt:chemin withWidth:largeur andHeight:hauteur];
        return YES;
    } @catch (NSException *e) {
        return NO;
    }
}
