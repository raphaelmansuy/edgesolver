NVCC ?= nvcc
ARCH ?= native

all: edgesolver-cuda

edgesolver-cuda: hpr_lp.cu
	$(NVCC) -O3 -std=c++17 -arch=$(ARCH) hpr_lp.cu -o edgesolver-cuda

clean:
	rm -f edgesolver-cuda
