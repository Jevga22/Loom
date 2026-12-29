#ifndef LOOM_MATRIX_H
#define LOOM_MATRIX_H
#include <stdbool.h>
typedef struct { double elements[16]; } LoomTransformMatrix;
LoomTransformMatrix loom_matrix_rotation(double angle, double x, double y, double z);
LoomTransformMatrix loom_matrix_mix(LoomTransformMatrix a, LoomTransformMatrix b, double k);
LoomTransformMatrix loom_matrix_concat(LoomTransformMatrix a, LoomTransformMatrix b);
LoomTransformMatrix loom_matrix_translate(LoomTransformMatrix a, double x, double y, double z);
LoomTransformMatrix loom_matrix_scale(LoomTransformMatrix a, double x, double y, double z);
LoomTransformMatrix loom_matrix_rotate(LoomTransformMatrix a, double angle, double x, double y, double z);
typedef struct { double x, y; bool found; } LoomMatrixHit;
LoomMatrixHit loom_matrix_unpose(LoomTransformMatrix t, double x, double y, double cx, double cy, bool plugin);
bool loom_matrix_translation(LoomTransformMatrix t);
#endif
