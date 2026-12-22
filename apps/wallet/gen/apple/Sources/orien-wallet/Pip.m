// OrienTube videos go on in the iPhone's own picture in picture when the app
// is left. iOS refuses that to a video inside a web page, so a silent copy of
// the same stream runs behind the page while one plays, at its lowest quality.
// Leaving the app, the copy takes over with the sound; coming back, the page's
// video goes on from where it got to. Closing the video's page inside the app
// pops it out too ("loose"); its return button opens that page again. Rust attaches it to the web view (lib.rs).
@import AVFoundation;
@import AVKit;
@import UIKit;
@import WebKit;

static NSString *const VIDEO = @"document.querySelector('bunny-stream-video')?.shadowRoot?.querySelector('video')";
static NSString *const HOST = @"player.mediadelivery.net";
static const double QUIET = 400000; // Bits a second while it's only standing by.

@interface OrienPip : NSObject <WKScriptMessageHandler, AVPictureInPictureControllerDelegate>
@property (weak) WKWebView *web;
@property (strong) WKFrameInfo *frame;
@property (strong) WKContentWorld *world;
@property (strong) AVPlayer *player;
@property (strong) UIView *stage;
@property (strong) AVPictureInPictureController *pip;
@property (copy) NSString *source;
@property (strong) NSDate *heard;
@property BOOL out;
@property BOOL loose; // Its page is closed: the picture is all there is.
@property (copy) NSString *resume; // The video its page opens again,
@property double resumeAt;         // and where it had got to.
@end

@implementation OrienPip

+ (void)attach:(WKWebView *)web {
    static OrienPip *only;
    if (only || !web || !AVPictureInPictureController.isPictureInPictureSupported) return;
    only = [OrienPip new];
    only.web = web;
    // A world of its own: the player's page can neither call this nor see it.
    only.world = [WKContentWorld worldWithName:@"orien-pip"];
    WKUserContentController *content = web.configuration.userContentController;
    [content addScriptMessageHandler:only contentWorld:only.world name:@"orienPip"];
    NSString *watch = [NSString stringWithFormat:@
        "if (window === top) document.addEventListener('orien-video-leave', () => webkit.messageHandlers.orienPip.postMessage({ leave: true }));"
        "else if (location.hostname === '%@') {"
        "  let on;"
        "  const send = m => webkit.messageHandlers.orienPip.postMessage(m);"
        "  const tell = () => {"
        "    const v = %@; if (!v) return;"
        "    if (on !== v) { on = v; for (const e of ['play', 'playing', 'pause', 'seeked', 'ended', 'ratechange']) v.addEventListener(e, tell); }"
        "    send({ source: v.getRootNode().host.getAttribute('src') || '', at: v.currentTime, rate: v.playbackRate,"
        "      playing: !v.paused && !v.ended && v.readyState > 2 && v.webkitPresentationMode === 'inline' });"
        "  };"
        "  setInterval(tell, 1000);"
        "  addEventListener('pagehide', () => send({ gone: true }));"
        "}", HOST, VIDEO];
    [content addUserScript:[[WKUserScript alloc] initWithSource:watch injectionTime:WKUserScriptInjectionTimeAtDocumentEnd forMainFrameOnly:NO inContentWorld:only.world]];
    [NSNotificationCenter.defaultCenter addObserver:only selector:@selector(returned) name:UIApplicationDidBecomeActiveNotification object:nil];
    [NSTimer scheduledTimerWithTimeInterval:1 target:only selector:@selector(check) userInfo:nil repeats:YES];
}

- (void)run:(NSString *)script {
    if (self.frame && self.web) [self.web evaluateJavaScript:script inFrame:self.frame inContentWorld:self.world completionHandler:nil];
}

- (void)userContentController:(WKUserContentController *)content didReceiveScriptMessage:(WKScriptMessage *)message {
    if (![message.body isKindOfClass:NSDictionary.class]) return;
    NSDictionary *said = message.body;
    if (message.frameInfo.isMainFrame) { if ([said[@"leave"] boolValue]) [self leave]; return; }
    if (![message.frameInfo.securityOrigin.host isEqualToString:HOST]) return;
    if ([said[@"gone"] boolValue]) {
        // Whether it was left while playing may still be on its way.
        AVPlayer *player = self.player;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 2), dispatch_get_main_queue(), ^{
            if (player && player == self.player && !self.loose && -self.heard.timeIntervalSinceNow > 0.4) [self drop];
        });
        return;
    }
    NSString *source = [said[@"source"] isKindOfClass:NSString.class] ? said[@"source"] : @"";
    double at = [said[@"at"] doubleValue];
    float rate = [said[@"rate"] floatValue];
    BOOL playing = [said[@"playing"] boolValue];
    if (self.loose) {
        // Another video, or this one's page again: the picture makes way.
        if (!playing || [source isEqualToString:self.source]) return;
        if ([[self name:source] isEqualToString:[self name:self.source]]) [self keep];
        [self end];
    }
    if (self.out) return;
    if (playing && self.resume) {
        if ([[self name:source] isEqualToString:self.resume]) at = self.resumeAt;
        else self.resume = nil;
    }
    self.frame = message.frameInfo;
    self.heard = NSDate.date;
    if (self.player && ![source isEqualToString:self.source]) [self drop];
    if (!self.player) {
        if (!playing || ![self stand:source]) return;
        self.frame = message.frameInfo;
        self.heard = NSDate.date;
    }
    if (!playing) { [self.player pause]; return; }
    if (self.resume) {
        self.resume = nil;
        [self run:[NSString stringWithFormat:@"{ const v = %@; if (v) v.currentTime = %f; }", VIDEO, at]];
    }
    if (fabs(CMTimeGetSeconds(self.player.currentTime) - at) > 1) [self.player seekToTime:CMTimeMakeWithSeconds(at + 0.2, 600)];
    if (self.player.rate != rate) self.player.rate = rate > 0 ? rate : 1;
}

/// The video a stream belongs to: .../<video>/playlist.m3u8
- (NSString *)name:(NSString *)source {
    return [NSURL URLWithString:source].URLByDeletingLastPathComponent.lastPathComponent ?: @"";
}

- (void)keep {
    double at = CMTimeGetSeconds(self.player.currentTime);
    self.resume = isfinite(at) ? [self name:self.source] : nil;
    self.resumeAt = at;
}

/// Its page is closing inside the app: out it pops.
- (void)leave {
    if (!self.player) return;
    if (self.out) { self.loose = YES; return; }
    if (self.player.rate == 0 || !self.pip.isPictureInPicturePossible) { [self drop]; return; }
    self.loose = YES;
    // Being left altogether: iOS brings the picture up by itself.
    if (UIApplication.sharedApplication.applicationState != UIApplicationStateActive) return;
    self.player.muted = NO;
    self.player.currentItem.preferredPeakBitRate = 0;
    [self.pip startPictureInPicture];
}

/// The picture closes for good.
- (void)end {
    if (self.pip.isPictureInPictureActive) [self.pip stopPictureInPicture];
    self.out = NO;
    self.loose = NO;
    [self drop];
}

- (void)finished:(NSNotification *)note {
    if (self.out && note.object == self.player.currentItem) [self.pip stopPictureInPicture];
}

/// Sets the silent copy going behind the page.
- (BOOL)stand:(NSString *)source {
    NSURL *url = [NSURL URLWithString:source];
    UIView *holder = self.web.superview;
    if (![url.scheme isEqualToString:@"https"] || ![url.host hasSuffix:@".b-cdn.net"] || !holder) return NO;
    AVPlayer *player = [AVPlayer playerWithURL:url];
    player.muted = YES;
    player.currentItem.preferredPeakBitRate = QUIET;
    // Where the video sits on its page: the picture grows out of there.
    CGFloat width = holder.bounds.size.width;
    UIView *stage = [[UIView alloc] initWithFrame:CGRectMake(0, holder.safeAreaInsets.top + 56, width, width * 9 / 16)];
    stage.userInteractionEnabled = NO;
    AVPlayerLayer *layer = [AVPlayerLayer playerLayerWithPlayer:player];
    layer.frame = stage.bounds;
    [stage.layer addSublayer:layer];
    [holder insertSubview:stage belowSubview:self.web];
    AVPictureInPictureController *pip = [[AVPictureInPictureController alloc] initWithPlayerLayer:layer];
    if (!pip) { [stage removeFromSuperview]; return NO; }
    // Sound outside the app needs this kind of session. Mixed, or starting
    // the copy pauses the page's own video, whose sound is WebKit's.
    [AVAudioSession.sharedInstance setCategory:AVAudioSessionCategoryPlayback withOptions:AVAudioSessionCategoryOptionMixWithOthers error:nil];
    pip.canStartPictureInPictureAutomaticallyFromInline = YES;
    pip.delegate = self;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(finished:) name:AVPlayerItemDidPlayToEndTimeNotification object:player.currentItem];
    self.source = source;
    self.player = player;
    self.stage = stage;
    self.pip = pip;
    return YES;
}

- (void)drop {
    if (self.out) return;
    [self.player pause];
    if (self.player) [NSNotificationCenter.defaultCenter removeObserver:self name:AVPlayerItemDidPlayToEndTimeNotification object:self.player.currentItem];
    self.pip.delegate = nil;
    [self.stage removeFromSuperview];
    self.pip = nil;
    self.stage = nil;
    self.player = nil;
    self.source = nil;
    self.frame = nil;
}

/// The video's page is gone without a word: so is the copy.
- (void)check {
    if (self.player && !self.out && !self.loose && UIApplication.sharedApplication.applicationState == UIApplicationStateActive
        && -self.heard.timeIntervalSinceNow > 3) [self drop];
}

- (void)returned {
    self.heard = NSDate.date;
    if (self.loose && !self.pip.isPictureInPictureActive) [self end];
    else if (self.pip.isPictureInPictureActive && !self.loose) [self.pip stopPictureInPicture];
}

- (void)pictureInPictureControllerWillStartPictureInPicture:(AVPictureInPictureController *)pip {
    self.out = YES;
    self.player.muted = NO;
    self.player.currentItem.preferredPeakBitRate = 0;
    if (self.player.rate == 0) [self.player play];
    if (!self.loose) [self run:[NSString stringWithFormat:@"%@?.pause()", VIDEO]];
}

- (void)pictureInPictureController:(AVPictureInPictureController *)pip failedToStartPictureInPictureWithError:(NSError *)error {
    if (self.loose) [self end];
    else [self back:NO];
}

- (void)pictureInPictureController:(AVPictureInPictureController *)pip restoreUserInterfaceForPictureInPictureStopWithCompletionHandler:(void (^)(BOOL))done {
    if (self.loose) {
        [self keep];
        // Only letters, digits and dashes reach the page.
        NSString *name = self.resume;
        if (name && [[NSUUID alloc] initWithUUIDString:name])
            [self.web evaluateJavaScript:[NSString stringWithFormat:@"window.dispatchEvent(new CustomEvent('orien-video', { detail: '%@' }))", name] completionHandler:nil];
    }
    done(YES);
}

- (void)pictureInPictureControllerDidStopPictureInPicture:(AVPictureInPictureController *)pip {
    if (self.loose) [self end];
    else [self back:self.player.rate > 0];
}

/// Hands the video back to its page, where it got to.
- (void)back:(BOOL)playing {
    if (!self.out) return;
    double at = CMTimeGetSeconds(self.player.currentTime);
    self.player.muted = YES;
    self.player.currentItem.preferredPeakBitRate = QUIET;
    [self.player pause];
    self.out = NO;
    self.heard = NSDate.date;
    if (isfinite(at)) [self run:[NSString stringWithFormat:@"{ const v = %@; if (v) { v.currentTime = %f; if (%@) void v.play().catch(() => {}); } }", VIDEO, at, playing ? @"true" : @"false"]];
}

@end
