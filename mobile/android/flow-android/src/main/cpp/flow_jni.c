/* Android JNI bridge connecting dev.flowlang.FlowEngine to include/flow_runtime.h */

#include <jni.h>
#include <stdint.h>
#include <stdlib.h>

#include "flow_runtime.h"

static void throw_flow_exception(JNIEnv* env, int32_t code, const FlowRuntime* rt) {
    jclass ex_cls = (*env)->FindClass(env, "dev/flowlang/FlowException");
    if (ex_cls == NULL) {
        return;
    }
    const char* err_msg = flow_runtime_last_error(rt);
    jstring jmsg = (*env)->NewStringUTF(env, err_msg != NULL ? err_msg : "Flow runtime error");
    jmethodID ctor = (*env)->GetMethodID(env, ex_cls, "<init>", "(ILjava/lang/String;)V");
    if (ctor != NULL && jmsg != NULL) {
        jobject ex_obj = (*env)->NewObject(env, ex_cls, ctor, (jint)code, jmsg);
        if (ex_obj != NULL) {
            (*env)->Throw(env, (jthrowable)ex_obj);
        }
    } else {
        (*env)->ThrowNew(env, ex_cls, err_msg != NULL ? err_msg : "Flow runtime error");
    }
    if (jmsg != NULL) {
        (*env)->DeleteLocalRef(env, jmsg);
    }
    (*env)->DeleteLocalRef(env, ex_cls);
}

JNIEXPORT jstring JNICALL
Java_dev_flowlang_FlowEngine_nativeVersion(JNIEnv* env, jclass clazz) {
    (void)clazz;
    const char* version = flow_runtime_version();
    return (*env)->NewStringUTF(env, version != NULL ? version : "unknown");
}

JNIEXPORT jlong JNICALL
Java_dev_flowlang_FlowEngine_nativeCreate(JNIEnv* env, jclass clazz) {
    (void)env;
    (void)clazz;
    FlowRuntime* rt = flow_runtime_create();
    return (jlong)(uintptr_t)rt;
}

JNIEXPORT void JNICALL
Java_dev_flowlang_FlowEngine_nativeDestroy(JNIEnv* env, jclass clazz, jlong handle) {
    (void)env;
    (void)clazz;
    if (handle == 0) {
        return;
    }
    FlowRuntime* rt = (FlowRuntime*)(uintptr_t)handle;
    flow_runtime_destroy(rt);
}

JNIEXPORT jstring JNICALL
Java_dev_flowlang_FlowEngine_nativeEvalSource(
    JNIEnv* env,
    jclass clazz,
    jlong handle,
    jstring source
) {
    (void)clazz;
    FlowRuntime* rt = (FlowRuntime*)(uintptr_t)handle;
    if (source == NULL) {
        char* unused = NULL;
        int32_t rc = flow_runtime_eval_source(rt, NULL, &unused);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    const char* c_source = (*env)->GetStringUTFChars(env, source, NULL);
    if (c_source == NULL) {
        return NULL;
    }

    char* out_stdout = NULL;
    int32_t rc = flow_runtime_eval_source(rt, c_source, &out_stdout);
    (*env)->ReleaseStringUTFChars(env, source, c_source);

    if (rc != FLOW_OK) {
        flow_runtime_free_string(out_stdout);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    jstring result = (*env)->NewStringUTF(env, out_stdout != NULL ? out_stdout : "");
    flow_runtime_free_string(out_stdout);
    return result;
}

JNIEXPORT jbyteArray JNICALL
Java_dev_flowlang_FlowEngine_nativeCompileBytecode(
    JNIEnv* env,
    jclass clazz,
    jlong handle,
    jstring source
) {
    (void)clazz;
    FlowRuntime* rt = (FlowRuntime*)(uintptr_t)handle;
    if (source == NULL) {
        uint8_t* unused_bytes = NULL;
        size_t unused_len = 0;
        int32_t rc = flow_runtime_compile_bytecode(rt, NULL, &unused_bytes, &unused_len);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    const char* c_source = (*env)->GetStringUTFChars(env, source, NULL);
    if (c_source == NULL) {
        return NULL;
    }

    uint8_t* out_bytes = NULL;
    size_t out_len = 0;
    int32_t rc = flow_runtime_compile_bytecode(rt, c_source, &out_bytes, &out_len);
    (*env)->ReleaseStringUTFChars(env, source, c_source);

    if (rc != FLOW_OK) {
        flow_runtime_free_bytes(out_bytes, out_len);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    jbyteArray arr = (*env)->NewByteArray(env, (jsize)out_len);
    if (arr != NULL && out_bytes != NULL && out_len > 0) {
        (*env)->SetByteArrayRegion(env, arr, 0, (jsize)out_len, (const jbyte*)out_bytes);
    }
    flow_runtime_free_bytes(out_bytes, out_len);
    return arr;
}

JNIEXPORT jstring JNICALL
Java_dev_flowlang_FlowEngine_nativeRunBytecode(
    JNIEnv* env,
    jclass clazz,
    jlong handle,
    jbyteArray bytecode
) {
    (void)clazz;
    FlowRuntime* rt = (FlowRuntime*)(uintptr_t)handle;
    if (bytecode == NULL) {
        char* unused = NULL;
        int32_t rc = flow_runtime_run_bytecode(rt, NULL, 0, &unused);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    jsize len = (*env)->GetArrayLength(env, bytecode);
    jbyte* elems = (*env)->GetByteArrayElements(env, bytecode, NULL);
    if (elems == NULL) {
        return NULL;
    }

    char* out_stdout = NULL;
    int32_t rc = flow_runtime_run_bytecode(rt, (const uint8_t*)elems, (size_t)len, &out_stdout);
    (*env)->ReleaseByteArrayElements(env, bytecode, elems, JNI_ABORT);

    if (rc != FLOW_OK) {
        flow_runtime_free_string(out_stdout);
        throw_flow_exception(env, rc, rt);
        return NULL;
    }

    jstring result = (*env)->NewStringUTF(env, out_stdout != NULL ? out_stdout : "");
    flow_runtime_free_string(out_stdout);
    return result;
}

JNIEXPORT jstring JNICALL
Java_dev_flowlang_FlowEngine_nativeLastError(JNIEnv* env, jclass clazz, jlong handle) {
    (void)clazz;
    const FlowRuntime* rt = (const FlowRuntime*)(uintptr_t)handle;
    const char* err = flow_runtime_last_error(rt);
    return (*env)->NewStringUTF(env, err != NULL ? err : "");
}
