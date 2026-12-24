NVCC ?= nvcc
ARCH ?= native

all: kortral-cuda

kortral-cuda: hpr_lp.cu
	$(NVCC) -O3 -std=c++17 -arch=$(ARCH) hpr_lp.cu -o kortral-cuda

clean:
	rm -f kortral-cuda
