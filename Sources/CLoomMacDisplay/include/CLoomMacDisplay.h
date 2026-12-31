#import <QuartzCore/QuartzCore.h>
#import "LoomRustCalls.h"
#import "LoomSceneLayer.h"
#import "loom_text_tools.h"

NS_ASSUME_NONNULL_BEGIN

@class NSView;

typedef NS_ENUM(uint32_t, LoomMacDisplayResult) {
    LoomMacDisplayResultIdle, LoomMacDisplayResultChanged, LoomMacDisplayResultFallback
};

typedef NS_ENUM(uint32_t, LoomMacResource) {
    LoomMacResourceText = 9, LoomMacResourcePicture, LoomMacResourceMedia,
    LoomMacResourceVector, LoomMacResourceControl, LoomMacResourceShader = 29, LoomMacResourceGlass = 40, LoomMacResourceGlassGroup = 46
};

id LoomMacPaintImage(CGImageRef _Nullable image, CGFloat scale, CALayerContentsGravity gravity, BOOL clips, CGRect center, BOOL antialiased);
id LoomMacPaintPair(CGImageRef _Nullable image, CGFloat scale, CGImageRef _Nullable overlay, CGFloat overlayScale);
id LoomMacPaintDeferred(NSInteger job, CGFloat scale, CALayerContentsGravity gravity);
typedef id _Nullable (^LoomMacLayerPaint)(CALayer *layer, id _Nullable kept);
typedef id _Nonnull (^LoomMacInlineBinding)(CALayer *layer, id _Nullable kept, CGPoint origin);
typedef NSArray * _Nonnull (^LoomMacRevealPaths)(NSArray<NSNumber *> *counts);
id LoomMacRevealText(id ink, CAShapeLayer *mask, LoomMacRevealPaths paths);
id LoomMacTextMedia(id ink, CGSize measured, BOOL smooth, LoomMacInlineBinding mount);
id _Nullable LoomMacKeptPaint(CALayer *layer);
id _Nullable LoomMacKeptMedia(CALayer *layer);
id LoomMacPaintGrown(CGFloat scale, CALayerContentsGravity gravity, BOOL clips, LoomMacLayerPaint paint);

// The animation of the view for a morph of a text, passed once. kind: 0 none, 1 a timing curve with the control points
// x1, y1, x2, y2, 2 a spring, whose settle is 0 when the spring decides its own length.
typedef struct {
    int kind;
    float x1, y1, x2, y2;
    double duration, delay, mass, stiffness, damping, settle;
} LoomMacMorphCurve;
// Builds a morph of a text inside its container: the groups of leaving, moving and entering layers, their blur, the
// reveal of a height that changes from revealFrom, and every layer of the plan with its animations.
void LoomMacPlayMorph(CALayer *container, const LoomTextMorphLayer *layers, LoomTextMorphPlan plan, CGFloat revealFrom,
                      CGImageRef _Nullable oldLetters, CGImageRef _Nullable newLetters, CGImageRef _Nullable oldText, CGImageRef _Nullable newText,
                      NSArray *fills, LoomMacMorphCurve curve);

typedef struct { double distance, bounce; uint32_t scroll; bool missing, vertical; } LoomMacSlideMove;
typedef struct { double distance; uint64_t revision; uint32_t scroll; bool slid, render, due; } LoomMacSlideTurn;

@interface LoomMacDisplay : NSObject
@property (nonatomic, weak, nullable) NSView *frameView;
- (void)reviveArcs;
+ (void)performFrame:(void (NS_NOESCAPE ^)(void))updates;
- (instancetype)initWithRoot:(CALayer *)root NS_SWIFT_NAME(init(root:));
- (instancetype)initWithRoot:(CALayer *)root enabled:(BOOL)enabled NS_SWIFT_NAME(init(root:enabled:));
- (instancetype)init NS_UNAVAILABLE;
@property (nonatomic, copy, nullable) uint64_t (^decodedPicture)(NSString *name);
@property (nonatomic, copy, nullable) void (^sceneModel)(NSString *name, void (^complete)(NSData *_Nullable payload));
@property (nonatomic, copy, nullable) void (^sceneChanged)(void);
@property (nonatomic, copy, nullable) void (^maskImage)(NSString *name, void (NS_NOESCAPE ^use)(CGImageRef image));
@property (nonatomic, copy, nullable) void (^gradientSpace)(CAGradientLayer *layer, NSString *_Nullable name, NSInteger samples, NSNumber *_Nullable sampleAt);
@property (nonatomic, copy, nullable) id _Nullable (^wallpaperImage)(NSString *name, id _Nullable kept, CGSize size, void (NS_NOESCAPE ^use)(CGImageRef image));
@property (nonatomic, copy, nullable) CALayer *_Nonnull (^blurLayer)(CGSize radius, CGSize scale, CGRect within, uint32_t flags, CGFloat contentsScale, LoomShaderList *_Nullable shader);
@property (nonatomic, copy, nullable) CALayer *_Nullable (^shaderLayer)(uint64_t identifier, uint32_t instance, CGRect frame, LoomShaderList *_Nullable shader);
@property (nonatomic, copy, nullable) CALayer *_Nullable (^shaderSource)(CALayer *resource);
@property (nonatomic, copy, nullable) void (^afterPresent)(void);
@property (nonatomic, readonly, nullable) NSString *fallbackReason;
@property (nonatomic, nullable) CGColorRef backgroundColor;
@property (nonatomic) CFTimeInterval removalDuration;
@property (nonatomic, readonly) CALayer *lowerRoot;
@property (nonatomic, readonly) CALayer *upperRoot;
@property (nonatomic, readonly, nullable) CALayer *liftRoot;
@property (nonatomic, readonly) BOOL hasUpperContent;
@property (nonatomic) BOOL raisesInScrolls;
- (CALayer *)rootOfRoute:(NSUInteger)index isForeground:(BOOL)isForeground NS_SWIFT_NAME(root(route:isForeground:));
- (void)placePin:(nullable CALayer *)layer at:(CGFloat)y fixed:(BOOL)fixed;
- (void)scrollPins:(CGFloat)offset;
- (nullable CALayer *)pinnedLayerOfNode:(uint32_t)node ordinal:(uint32_t)ordinal NS_SWIFT_NAME(pinnedLayer(node:ordinal:));
- (nullable CALayer *)lettersOnPage:(uint64_t)page node:(uint32_t)node ordinal:(uint32_t)ordinal NS_SWIFT_NAME(letters(page:node:ordinal:));
- (nullable CALayer *)lastLayerOnPage:(uint64_t)page scroll:(uint32_t)scroll NS_SWIFT_NAME(lastLayer(page:scroll:));
- (void)routePage:(uint64_t)page index:(NSUInteger)index node:(uint32_t)node ordinal:(uint32_t)ordinal NS_SWIFT_NAME(route(page:index:node:ordinal:));
@property (nonatomic) BOOL requiresResolvedPictures;
@property (nonatomic) BOOL providesTextFields;
@property (nonatomic, copy, nullable) id _Nullable (^resourceLayer)(LoomMacResource resource, uint64_t identity, uint32_t instance, NSString *name, CGRect frame, BOOL paint, uint32_t textFlags);
@property (nonatomic, copy, nullable) void (^glassPress)(CALayer *layer, CGFloat scale, CGFloat dx, CGFloat dy);
@property (nonatomic, copy, nullable) void (^thumbLens)(CALayer *host, CGRect frame, CGFloat progress, CGFloat scale, uint32_t flags, CGRect bounds, CGRect mask, CGFloat cornerRadius);
@property (nonatomic, copy, nullable) id _Nullable (^resourceContent)(LoomMacResource resource, uint64_t identity, uint32_t instance, CGRect frame, uint32_t textFlags, LoomShaderList *_Nullable shader);
@property (nonatomic, copy, nullable) void (^mediaOpacity)(CALayer *layer, CGFloat own, float shown, CGFloat sampled);
@property (nonatomic, copy, nullable) void (^loopChanged)(CALayer *layer, BOOL playing);
@property (nonatomic, copy, nullable) BOOL (^protectLayer)(CALayer *layer, BOOL active);
@property (nonatomic, copy, nullable) void (^detachInline)(id slot);
@property (nonatomic, copy, nullable) void (^bindDeferredPaint)(NSInteger job, CALayer *layer);
- (NSArray<CALayer *> *)layersInsidePage:(uint64_t)page node:(uint32_t)node ordinal:(uint32_t)ordinal NS_SWIFT_NAME(layers(page:node:ordinal:));
- (LoomMacSlideTurn)slidePage:(uint64_t)page moves:(const LoomMacSlideMove *)moves count:(NSUInteger)count slid:(uint32_t)slid shown:(double)shown scale:(CGFloat)scale now:(double)now NS_SWIFT_NAME(slide(page:moves:count:slid:shown:scale:now:));
- (LoomMacDisplayResult)presentPage:(uint64_t)page scale:(CGFloat)scale NS_SWIFT_NAME(present(page:scale:));
@end

NS_ASSUME_NONNULL_END
