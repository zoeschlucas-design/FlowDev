# Standalone Zero-Rust C99 Embeddable Flow Runtime (libflow.a & libflow.so)
CC      ?= cc
AR      ?= ar
CFLAGS  ?= -std=c99 -Wall -Wextra -Werror -O2 -fPIC -D_POSIX_C_SOURCE=200809L
INCLUDES = -I../../include -I.
LDFLAGS  = -lpthread

UNAME_S := $(shell uname -s)
ifeq ($(UNAME_S),Darwin)
  SHARED_EXT = dylib
  SHARED_FLAGS = -dynamiclib -install_name @rpath/libflow.dylib
else
  SHARED_EXT = so
  SHARED_FLAGS = -shared
endif

SRCS = flow_api.c flow_vm.c flow_json.c flow_net.c flow_threads.c
OBJS = $(SRCS:.c=.o)
HDRS = flow_internal.h flow_runtime_ext.h ../../include/flow_runtime.h

TARGET_STATIC = libflow.a
TARGET_SHARED = libflow.$(SHARED_EXT)

.PHONY: all clean test

all: $(TARGET_STATIC) $(TARGET_SHARED)

%.o: %.c $(HDRS)
	$(CC) $(CFLAGS) $(INCLUDES) -c $< -o $@

$(TARGET_STATIC): $(OBJS)
	$(AR) rcs $@ $(OBJS)

$(TARGET_SHARED): $(OBJS)
	$(CC) $(SHARED_FLAGS) -o $@ $(OBJS) $(LDFLAGS)

test: all
	./test_c_runtime.sh

clean:
	rm -f $(OBJS) $(TARGET_STATIC) $(TARGET_SHARED)
